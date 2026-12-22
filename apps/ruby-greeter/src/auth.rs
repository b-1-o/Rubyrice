use greetd_ipc::{
    codec::SyncCodec, AuthMessageType, ErrorType, Request, Response,
};
use std::{
    env,
    os::unix::net::UnixStream,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use zeroize::Zeroize;

#[derive(Debug)]
pub enum AuthEvent {
    Prompt {
        message: String,
        secret: bool,
        answer: Sender<Option<String>>,
    },
    Notice(String),
    Failed(String),
    Started,
}

fn send_request(stream: &mut UnixStream, request: &Request) -> Result<(), String> {
    request.write_to(stream).map_err(|error| error.to_string())
}

fn read_response(stream: &mut UnixStream) -> Result<Response, String> {
    Response::read_from(stream).map_err(|error| error.to_string())
}

/// Starts a greetd authentication conversation on a worker thread.
///
/// Secrets are never logged or persisted. Each secret response is explicitly
/// zeroized after the greetd IPC codec has written it to the socket.
pub fn start(username: String, events: Sender<AuthEvent>) {
    thread::Builder::new()
        .name("ruby-greeter-auth".into())
        .spawn(move || {
            if username.trim().is_empty() {
                let _ = events.send(AuthEvent::Failed("Enter a username.".into()));
                return;
            }

            let Some(socket_path) = env::var_os("GREETD_SOCK") else {
                let _ = events.send(AuthEvent::Failed(
                    "greetd IPC is unavailable. This is preview mode.".into(),
                ));
                return;
            };

            let mut stream = match UnixStream::connect(socket_path) {
                Ok(stream) => stream,
                Err(_) => {
                    let _ = events.send(AuthEvent::Failed(
                        "Cannot connect to the login service.".into(),
                    ));
                    return;
                }
            };

            let create = Request::CreateSession {
                username: username.trim().to_string(),
            };
            if let Err(error) = send_request(&mut stream, &create) {
                let _ = events.send(AuthEvent::Failed(format!(
                    "Cannot start login: {error}"
                )));
                return;
            }

            loop {
                let response = match read_response(&mut stream) {
                    Ok(response) => response,
                    Err(_) => {
                        let _ = events.send(AuthEvent::Failed(
                            "The login service disconnected.".into(),
                        ));
                        return;
                    }
                };

                match response {
                    Response::Success => {
                        let request = Request::StartSession {
                            cmd: vec!["/usr/bin/start-hyprland".to_string()],
                            env: vec![
                                "XDG_SESSION_TYPE=wayland".to_string(),
                                "XDG_CURRENT_DESKTOP=Hyprland".to_string(),
                                "XDG_SESSION_DESKTOP=Hyprland".to_string(),
                                "MOZ_ENABLE_WAYLAND=1".to_string(),
                                "QT_QPA_PLATFORM=wayland".to_string(),
                            ],
                        };

                        if let Err(_) = send_request(&mut stream, &request) {
                            let _ = events.send(AuthEvent::Failed(
                                "Could not start the Hyprland session.".into(),
                            ));
                            return;
                        }

                        match read_response(&mut stream) {
                            Ok(Response::Success) => {
                                let _ = events.send(AuthEvent::Started);
                            }
                            Ok(Response::Error { description, .. }) => {
                                let _ = events.send(AuthEvent::Failed(format!(
                                    "Session could not start: {description}"
                                )));
                            }
                            Ok(Response::AuthMessage { .. }) => {
                                let _ = events.send(AuthEvent::Failed(
                                    "Unexpected authentication prompt while starting the session.".into(),
                                ));
                            }
                            Err(_) => {
                                let _ = events.send(AuthEvent::Failed(
                                    "No response from the session manager.".into(),
                                ));
                            }
                        }
                        return;
                    }
                    Response::AuthMessage {
                        auth_message_type,
                        auth_message,
                    } => {
                        match auth_message_type {
                            AuthMessageType::Info | AuthMessageType::Error => {
                                let _ = events.send(AuthEvent::Notice(auth_message));
                                let request =
                                    Request::PostAuthMessageResponse { response: None };
                                if send_request(&mut stream, &request).is_err() {
                                    let _ = events.send(AuthEvent::Failed(
                                        "Could not continue the authentication conversation.".into(),
                                    ));
                                    return;
                                }
                            }
                            AuthMessageType::Visible | AuthMessageType::Secret => {
                                let secret = matches!(
                                    auth_message_type,
                                    AuthMessageType::Secret
                                );
                                let (answer_tx, answer_rx): (
                                    Sender<Option<String>>,
                                    Receiver<Option<String>>,
                                ) = mpsc::channel();

                                if events
                                    .send(AuthEvent::Prompt {
                                        message: auth_message,
                                        secret,
                                        answer: answer_tx,
                                    })
                                    .is_err()
                                {
                                    let cancel = Request::CancelSession;
                                    let _ = send_request(&mut stream, &cancel);
                                    return;
                                }

                                let Some(mut answer) = answer_rx.recv().ok().flatten() else {
                                    let cancel = Request::CancelSession;
                                    let _ = send_request(&mut stream, &cancel);
                                    let _ = events.send(AuthEvent::Failed(
                                        "Sign-in cancelled.".into(),
                                    ));
                                    return;
                                };

                                let mut request = Request::PostAuthMessageResponse {
                                    response: Some(answer.clone()),
                                };
                                let result = send_request(&mut stream, &request);

                                // Erase the original user answer and the request's
                                // serialized field as soon as the write completes.
                                answer.zeroize();
                                if let Request::PostAuthMessageResponse {
                                    response: Some(value),
                                } = &mut request
                                {
                                    value.zeroize();
                                }

                                if result.is_err() {
                                    let _ = events.send(AuthEvent::Failed(
                                        "Could not send the authentication response.".into(),
                                    ));
                                    return;
                                }
                            }
                        }
                    }
                    Response::Error {
                        error_type: ErrorType::AuthError,
                        ..
                    } => {
                        let _ = events.send(AuthEvent::Failed(
                            "Authentication failed. Check your login details.".into(),
                        ));
                        return;
                    }
                    Response::Error {
                        error_type: ErrorType::Error,
                        description,
                    } => {
                        let _ = events.send(AuthEvent::Failed(description));
                        return;
                    }
                }
            }
        })
        .expect("failed to spawn RubyGreeter authentication worker");
}
