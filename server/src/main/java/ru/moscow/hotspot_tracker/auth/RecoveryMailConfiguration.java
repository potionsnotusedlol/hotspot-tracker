package ru.moscow.hotspot_tracker.auth;

import org.springframework.beans.factory.ObjectProvider;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.mail.javamail.JavaMailSender;
import org.springframework.scheduling.concurrent.ThreadPoolTaskExecutor;
import org.springframework.util.StringUtils;

/** Configures the optional SMTP transport and a bounded worker for recovery mail. */
@Configuration(proxyBeanMethods = false)
public class RecoveryMailConfiguration {

    @Bean
    EmailSender recoveryEmailSender(
            @Value("${spring.mail.host:}") String host,
            @Value("${app.auth.email.from:}") String from,
            ObjectProvider<JavaMailSender> smtp) {
        return StringUtils.hasText(host) ? new SmtpEmailSender(smtp.getObject(), from) : new LoggingEmailSender();
    }

    @Bean(defaultCandidate = false)
    ThreadPoolTaskExecutor authMailExecutor() {
        ThreadPoolTaskExecutor worker = new ThreadPoolTaskExecutor();
        worker.setCorePoolSize(1);
        worker.setMaxPoolSize(1);
        worker.setQueueCapacity(128);
        worker.setThreadNamePrefix("auth-mail-");
        worker.setAwaitTerminationSeconds(5);
        return worker;
    }
}
