//! Delivery of account mail over SMTP (FR-AUTH-07), against a relay on a local port.

use std::sync::{Arc, Mutex};

use hotspot_server::auth::mail::{Kind, MailQueue, Mailer, SmtpMailer};
use hotspot_server::config::MailConfig;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// Every message received by the relay: the envelope recipient and the raw data.
type Inbox = Arc<Mutex<Vec<(String, String)>>>;

/// Speaks just enough SMTP to accept messages without TLS or authentication.
async fn serve(stream: TcpStream, inbox: Inbox) -> std::io::Result<()> {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    write.write_all(b"220 relay ready\r\n").await?;
    let mut recipient = String::new();
    while let Some(line) = lines.next_line().await? {
        let command = line.to_ascii_uppercase();
        if command.starts_with("RCPT TO:") {
            recipient = line[8..].trim_matches(['<', '>', ' ']).to_owned();
        }
        if command == "DATA" {
            write.write_all(b"354 go on\r\n").await?;
            let mut data = String::new();
            while let Some(line) = lines.next_line().await? {
                if line == "." {
                    break;
                }
                data.push_str(&line);
                data.push('\n');
            }
            inbox.lock().unwrap().push((recipient.clone(), data));
        }
        let reply: &[u8] = if command == "QUIT" {
            b"221 bye\r\n"
        } else {
            b"250 ok\r\n"
        };
        write.write_all(reply).await?;
    }
    Ok(())
}

async fn relay() -> (MailConfig, Inbox) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let inbox = Inbox::default();
    let received = inbox.clone();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(serve(stream, received.clone()));
        }
    });
    let config = MailConfig {
        host: "127.0.0.1".into(),
        port,
        from: "noreply@example.com".into(),
        auth: false,
        starttls: false,
        ..MailConfig::default()
    };
    (config, inbox)
}

#[tokio::test]
async fn each_kind_of_message_reaches_the_relay_with_its_token_in_the_body_only() {
    let (config, inbox) = relay().await;
    let queue = MailQueue::start(Arc::new(SmtpMailer::new(&config).unwrap()));

    queue.deliver(
        "a@example.com".into(),
        Kind::ConfirmEmail,
        "token-one".into(),
    );
    queue.deliver(
        "b@example.com".into(),
        Kind::ResetPassword,
        "token-two".into(),
    );
    queue.deliver("c@example.com".into(), Kind::PasswordChanged, String::new());
    queue.flush().await;

    let inbox = inbox.lock().unwrap();
    let expected = [
        (
            "a@example.com",
            "Confirm your Hotspot Tracker email",
            "token-one",
        ),
        (
            "b@example.com",
            "Reset your Hotspot Tracker password",
            "token-two",
        ),
        (
            "c@example.com",
            "Your Hotspot Tracker password was changed",
            "reset it again",
        ),
    ];
    assert_eq!(inbox.len(), expected.len());
    for ((recipient, data), (address, subject, text)) in inbox.iter().zip(expected) {
        assert_eq!(recipient, address);
        assert!(data.contains(&format!("Subject: {subject}\n")), "{data}");
        assert!(data.contains("From: noreply@example.com\n"), "{data}");
        let (headers, body) = data.split_once("\n\n").unwrap();
        assert!(body.contains(text) && !headers.contains("token-"), "{data}");
    }
}

#[test]
fn a_relay_needs_a_sender_address() {
    let config = MailConfig {
        host: "relay.example.com".into(),
        ..MailConfig::default()
    };
    let error = SmtpMailer::new(&config).err().unwrap();
    assert!(error.to_string().contains("MAIL_FROM"), "{error}");
}

#[tokio::test]
async fn an_unreachable_relay_is_an_error_of_the_job_and_not_of_the_queue() {
    let (mut config, inbox) = relay().await;
    let working = Arc::new(SmtpMailer::new(&config).unwrap());
    config.port = 1;
    let broken = SmtpMailer::new(&config).unwrap();
    assert!(
        broken
            .send("a@example.com", Kind::PasswordChanged, "")
            .is_err()
    );

    let queue = MailQueue::start(working);
    queue.submit(async { anyhow::bail!("the first job fails") });
    queue.submit(async { panic!("the second job panics") });
    queue.deliver("a@example.com".into(), Kind::PasswordChanged, String::new());
    queue.flush().await;
    assert_eq!(inbox.lock().unwrap().len(), 1);
}
