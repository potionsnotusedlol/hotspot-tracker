package ru.moscow.hotspot_tracker.bot;

import static org.assertj.core.api.Assertions.assertThat;

import org.junit.jupiter.api.Test;
import org.springframework.boot.context.properties.EnableConfigurationProperties;
import org.springframework.boot.test.context.runner.ApplicationContextRunner;
import org.springframework.context.annotation.AnnotationConfigApplicationContext;
import org.springframework.context.annotation.Configuration;
import org.telegram.telegrambots.meta.generics.TelegramClient;

class BotProfileTest {

    private final ApplicationContextRunner runner = new ApplicationContextRunner()
            .withUserConfiguration(
                    Binding.class,
                    BotProperties.class,
                    StartCommand.class,
                    HelpCommand.class,
                    UpdateRouter.class,
                    ChatRateLimiter.class);

    @Test
    void thereIsNoBotWithoutItsProfile() {
        try (var context = new AnnotationConfigApplicationContext()) {
            context.scan("ru.moscow.hotspot_tracker.bot");
            context.refresh();

            assertThat(context.getBeanNamesForType(CommandHandler.class)).isEmpty();
            assertThat(context.getBeanNamesForType(UpdateRouter.class)).isEmpty();
            assertThat(context.getBeanNamesForType(ChatRateLimiter.class)).isEmpty();
            assertThat(context.getBeanNamesForType(BotProperties.class)).isEmpty();
            assertThat(context.getBeanNamesForType(LongPollingBot.class)).isEmpty();
            assertThat(context.getBeanNamesForType(TelegramClient.class)).isEmpty();
            assertThat(context.getBeanNamesForType(BotPolling.class)).isEmpty();
        }
    }

    @Test
    void startsWithATokenAndReadsTheSettings() {
        runner.withPropertyValues("spring.profiles.active=bot", "app.bot.token=123:test", "app.bot.rate-limit=5")
                .run(context -> {
                    assertThat(context).hasNotFailed();
                    assertThat(context.getBean(BotProperties.class).getRateLimit())
                            .isEqualTo(5);
                    assertThat(context).hasSingleBean(UpdateRouter.class);
                });
    }

    @Test
    void doesNotStartWithoutAToken() {
        runner.withPropertyValues("spring.profiles.active=bot", "app.bot.token= ")
                .run(context -> assertThat(context).getFailure().hasMessageContaining("set TELEGRAM_BOT_TOKEN"));
    }

    @Test
    void doesNotStartWithALimitThatAllowsNothing() {
        runner.withPropertyValues("spring.profiles.active=bot", "app.bot.token=123:test", "app.bot.rate-limit=0")
                .run(context -> assertThat(context).getFailure().hasMessageContaining("rate-limit"));
    }

    @Configuration(proxyBeanMethods = false)
    @EnableConfigurationProperties
    static class Binding {}
}
