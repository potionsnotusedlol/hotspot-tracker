package ru.moscow.hotspot_tracker.auth;

import org.springframework.mail.SimpleMailMessage;
import org.springframework.mail.javamail.JavaMailSender;
import org.springframework.util.StringUtils;

/** Sends the token as plain text; the recovery flow never places it in the subject. */
public final class SmtpEmailSender implements EmailSender {

    private final JavaMailSender smtp;
    private final String from;

    public SmtpEmailSender(JavaMailSender smtp, String from) {
        if (!StringUtils.hasText(from) || from.contains("\r") || from.contains("\n")) {
            throw new IllegalStateException("Set APP_AUTH_EMAIL_FROM to the SMTP sender address.");
        }
        this.smtp = smtp;
        this.from = from.trim();
    }

    @Override
    public void send(String email, String subject, String text) {
        SimpleMailMessage message = new SimpleMailMessage();
        message.setFrom(from);
        message.setTo(email);
        if (RecoveryMailQueue.CONFIRM.equals(subject)) {
            message.setSubject("Confirm your Hotspot Tracker email");
            message.setText(("Use this token to confirm your email:%n%n%s%n%n"
                            + "The token expires in 24 hours. If you did not sign up, ignore this message.")
                    .formatted(text));
        } else if (RecoveryMailQueue.RESET.equals(subject)) {
            message.setSubject("Reset your Hotspot Tracker password");
            message.setText(("Use this token to reset your Hotspot Tracker password:%n%n%s%n%n"
                            + "The token expires in one hour. If you did not request a reset, ignore this message.")
                    .formatted(text));
        } else if (RecoveryMailQueue.PASSWORD_CHANGED.equals(subject)) {
            message.setSubject("Your Hotspot Tracker password was changed");
            message.setText("Your password was reset. If you did not make this change, reset it again immediately.");
        } else {
            throw new IllegalArgumentException("Unsupported account mail kind.");
        }
        smtp.send(message);
    }
}
