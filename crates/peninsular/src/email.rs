//! Email sending abstraction with development-friendly backends.
//!
//! Production applications can implement [`EmailSender`] for SMTP, SendGrid,
//! Postmark, etc. The framework provides two built-in backends for development
//! and testing that require no external services:
//!
//! - [`StdoutEmailSender`] prints each message to stdout.
//! - [`FileEmailSender`] writes each message to a file in a directory.

use std::future::Future;
use std::path::{Path, PathBuf};

use chrono::Utc;

/// An email message to be sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Email {
    /// Recipient address.
    pub to: String,

    /// Sender address.
    pub from: String,

    /// Subject line.
    pub subject: String,

    /// Plain-text body.
    pub body: String,

    /// Optional HTML body.
    pub html_body: Option<String>,
}

impl Email {
    /// Create a new email with the given recipient, sender, and subject.
    pub fn new(to: impl Into<String>, from: impl Into<String>, subject: impl Into<String>) -> Self {
        Self {
            to: to.into(),
            from: from.into(),
            subject: subject.into(),
            body: String::new(),
            html_body: None,
        }
    }

    /// Set the plain-text body.
    pub fn with_body(mut self, body: impl Into<String>) -> Self {
        self.body = body.into();
        self
    }

    /// Set an optional HTML body.
    pub fn with_html_body(mut self, html: impl Into<String>) -> Self {
        self.html_body = Some(html.into());
        self
    }
}

/// Errors that can occur while sending email.
#[derive(Debug, thiserror::Error)]
pub enum EmailError {
    /// Failed to write the email to disk in development mode.
    #[error("failed to write email: {0}")]
    Io(#[from] std::io::Error),

    /// A backend-specific error.
    #[error("backend error: {0}")]
    Backend(String),
}

/// A backend that can deliver email messages.
pub trait EmailSender: Send + Sync + 'static {
    /// Send an email.
    fn send(&self, email: Email) -> impl Future<Output = Result<(), EmailError>> + Send;
}

/// Print emails to stdout.
///
/// Useful in development and during automated tests.
#[derive(Debug, Clone, Default)]
pub struct StdoutEmailSender;

impl StdoutEmailSender {
    /// Create a new stdout email sender.
    pub fn new() -> Self {
        Self
    }
}

impl EmailSender for StdoutEmailSender {
    async fn send(&self, email: Email) -> Result<(), EmailError> {
        println!("--- Email ---");
        println!("To:      {}", email.to);
        println!("From:    {}", email.from);
        println!("Subject: {}", email.subject);
        println!("Body:");
        println!("{}", email.body);

        if let Some(html) = email.html_body {
            println!("HTML:");
            println!("{html}");
        }

        println!("---");
        Ok(())
    }
}

/// Write emails to a directory, one file per message.
///
/// The filename includes a timestamp and a random suffix to avoid collisions.
/// This backend is ideal for development and integration tests because it
/// requires no network and lets tests read the generated messages.
#[derive(Debug, Clone)]
pub struct FileEmailSender {
    output_dir: PathBuf,
}

impl FileEmailSender {
    /// Create a new file email sender that writes to `output_dir`.
    pub fn new(output_dir: impl AsRef<Path>) -> Result<Self, EmailError> {
        let output_dir = output_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&output_dir)?;

        Ok(Self { output_dir })
    }

    /// Return the directory emails are written to.
    pub fn output_dir(&self) -> &Path {
        &self.output_dir
    }
}

impl EmailSender for FileEmailSender {
    async fn send(&self, email: Email) -> Result<(), EmailError> {
        let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
        let suffix = uuid::Uuid::new_v4().to_string();
        let filename = format!("{timestamp}_{suffix}.eml");
        let path = self.output_dir.join(filename);

        let mut content = format!(
            "To: {}\nFrom: {}\nSubject: {}\n\n{}",
            email.to, email.from, email.subject, email.body
        );

        if let Some(html) = email.html_body {
            content.push_str("\n\n--HTML--\n");
            content.push_str(&html);
        }

        tokio::fs::write(&path, content)
            .await
            .map_err(EmailError::Io)?;

        Ok(())
    }
}

/// Convenience sender that does nothing.
///
/// Useful in tests that only care about whether an email was attempted, not
/// its contents.
#[derive(Debug, Clone, Default)]
pub struct NullEmailSender;

impl EmailSender for NullEmailSender {
    async fn send(&self, _email: Email) -> Result<(), EmailError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stdout_sender_succeeds() {
        let sender = StdoutEmailSender::new();
        let email =
            Email::new("user@example.com", "app@example.com", "Hello").with_body("Welcome!");

        sender.send(email).await.unwrap();
    }

    #[tokio::test]
    async fn file_sender_writes_email_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let sender = FileEmailSender::new(dir.path()).unwrap();
        let email =
            Email::new("user@example.com", "app@example.com", "Hello").with_body("Welcome!");

        sender.send(email).await.unwrap();

        let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(files.len(), 1);

        let contents = std::fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert!(contents.contains("To: user@example.com"));
        assert!(contents.contains("Subject: Hello"));
        assert!(contents.contains("Welcome!"));
    }

    #[tokio::test]
    async fn null_sender_succeeds_silently() {
        let sender = NullEmailSender;
        let email = Email::new("user@example.com", "app@example.com", "Hello");

        sender.send(email).await.unwrap();
    }

    #[tokio::test]
    async fn html_body_is_written_by_stdout_and_file_senders() {
        let email = Email::new("user@example.com", "app@example.com", "Hello")
            .with_body("plain")
            .with_html_body("<p>html</p>");

        StdoutEmailSender::new().send(email.clone()).await.unwrap();

        let dir = tempfile::tempdir().unwrap();
        let sender = FileEmailSender::new(dir.path()).unwrap();
        assert_eq!(sender.output_dir(), dir.path());
        sender.send(email).await.unwrap();

        let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(files.len(), 1);
        let contents = std::fs::read_to_string(files[0].as_ref().unwrap().path()).unwrap();
        assert!(contents.contains("--HTML--"));
        assert!(contents.contains("<p>html</p>"));
    }
}
