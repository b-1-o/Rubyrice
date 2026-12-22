use async_channel::Sender;
use greetd_ipc::{
    codec::SyncCodec, AuthMessageType, ErrorType, Request, Response,
};
use std::{
    env,
    os::unix::net::UnixStream,
    sync::mpsc::{self, Sender as ReplySender},
    thread,
};
use zeroize::Zeroize;

#[derive(Debug)]
pub enum AuthEvent {
    Prompt {
        message: String,
        secret: bool,
        answer: ReplySender<Option<String>>,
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

fn prompt(
    stream: &mut UnixStream,
    events: &Sender<AuthEvent>,
    message: String,
    secret: bool,
) -> Result<(), String> {
    let (answer_tx, answer_rx) = mpsc::channel();
    events
        .send_blocking(AuthEvent::Prompt {
            message,
            secret,
            answer: answer_tx,
        })
        .map_err(|_| "Greeter UI closed".to_string())?;

    let Some(mut answer) = answer_rx.recv().map_err(|_| "Greeter UI closed".to_string())? else {
        let _ = send_request(stream, &Request::CancelSession);
        return Err("Sign-in cancelled.".into());
    };

    let mut request = Request::PostAuthMessageResponse {
        response: Some(answer.clone()),
    };
    let result = send_request(stream, &request);

    // Erase both the user answer and the request's copy after the IPC write.
    answer.zeroize();
    if let Request::PostAuthMessageResponse {
        response: Some(value),
    } = &mut request
    {
        value.zeroize();
    }

    result
}

/// Starts a complete greetd PAM conversation on a worker thread.
/// The GTK thread never blocks on IPC, and no secret is logged or persisted.
pub fn start(username: String, events: Sender<AuthEvent>) {
    thread::Builder::new()
        .name("ruby-greeter-auth".into())
        .spawn(move || {
            if username.trim().is_empty() {
                let _ = events.send_blocking(AuthEvent::Failed("Enter a username.".into()));
                return;
            }

            let Some(socket_path) = env::var_os("GREETD_SOCK") else {
                let _ = events.send_blocking(AuthEvent::Failed(
                    "greetd IPC is unavailable. This is preview mode.".into(),
                ));
                return;
            };

            let mut stream = match UnixStream::connect(socket_path) {
                Ok(stream) => stream,
                Err(_) => {
                    let _ = events.send_blocking(AuthEvent::Failed(
                        "Cannot connect to the login service.".into(),
                    ));
                    return;
                }
            };

            let request = Request::CreateSession {
                username: username.trim().to_string(),
            };
            if send_request(&mut stream, &request).is_err() {
                let _ = events.send_blocking(AuthEvent::Failed(
                    "Cannot start the login conversation.".into(),
                ));
                return;
            }

            loop {
                let response = match read_response(&mut stream) {
                    Ok(response) => response,
                    Err(_) => {
                        let _ = events.send_blocking(AuthEvent::Failed(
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

                        if send_request(&mut stream, &request).is_err() {
                            let _ = events.send_blocking(AuthEvent::Failed(
                                "Could not request the Hyprland session.".into(),
                            ));
                            return;
                        }

                        match read_response(&mut stream) {
                            Ok(Response::Success) => {
                                let _ = events.send_blocking(AuthEvent::Started);
                            }
                            Ok(Response::Error { description, .. }) => {
                                let _ = events.send_blocking(AuthEvent::Failed(format!(
                                    "Session could not start: {description}"
                                )));
                            }
                            Ok(Response::AuthMessage { .. }) => {
                                let _ = events.send_blocking(AuthEvent::Failed(
                                    "Unexpected prompt while starting the session.".into(),
                                ));
                            }
                            Err(_) => {
                                let _ = events.send_blocking(AuthEvent::Failed(
                                    "No response from the session manager.".into(),
                                ));
                            }
                        }
                        return;
                    }
                    Response::AuthMessage {
                        auth_message_type: AuthMessageType::Info,
                        auth_message,
                    } => {
                        let _ = events.send_blocking(AuthEvent::Notice(auth_message));
                        if send_request(
                            &mut stream,
                            &Request::PostAuthMessageResponse { response: None },
                        )
                        .is_err()
                        {
                            let _ = events.send_blocking(AuthEvent::Failed(
                                "Could not continue authentication.".into(),
                            ));
                            return;
                        }
                    }
                    Response::AuthMessage {
                        auth_message_type: AuthMessageType::Error,
                        auth_message,
                    } => {
                        let _ = events.send_blocking(AuthEvent::Notice(auth_message));
                        if send_request(
                            &mut stream,
                            &Request::PostAuthMessageResponse { response: None },
                        )
                        .is_err()
                        {
                            let _ = events.send_blocking(AuthEvent::Failed(
                                "Could not continue authentication.".into(),
                            ));
                            return;
                        }
                    }
                    Response::AuthMessage {
                        auth_message_type: AuthMessageType::Visible,
                        auth_message,
                    } => {
                        if let Err(error) =
                            prompt(&mut stream, &events, auth_message, false)
                        {
                            let _ = events.send_blocking(AuthEvent::Failed(error));
                            return;
                        }
                    }
                    Response::AuthMessage {
                        auth_message_type: AuthMessageType::Secret,
                        auth_message,
                    } => {
                        if let Err(error) =
                            prompt(&mut stream, &events, auth_message, true)
                        {
                            let _ = events.send_blocking(AuthEvent::Failed(error));
                            return;
                        }
                    }
                    Response::Error {
                        error_type: ErrorType::AuthError,
                        ..
                    } => {
                        let _ = events.send_blocking(AuthEvent::Failed(
                            "Authentication failed. Check your login details.".into(),
                        ));
                        return;
                    }
                    Response::Error {
                        error_type: ErrorType::Error,
                        description,
                    } => {
                        let _ = events.send_blocking(AuthEvent::Failed(description));
                        return;
                    }
                }
            }
        })
        .expect("failed to spawn RubyGreeter authentication worker");
}
