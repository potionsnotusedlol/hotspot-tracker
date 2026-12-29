package ru.moscow.hotspot_tracker.auth;

import java.util.concurrent.Future;
import java.util.concurrent.FutureTask;
import java.util.concurrent.RejectedExecutionException;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;
import org.springframework.beans.factory.annotation.Qualifier;
import org.springframework.core.task.TaskExecutor;
import org.springframework.stereotype.Component;
import org.springframework.transaction.support.TransactionSynchronization;
import org.springframework.transaction.support.TransactionSynchronizationManager;

/** Holds pending mail only in memory and only submits delivery after the token transaction commits. */
@Component
public class RecoveryMailQueue {

    static final String CONFIRM = "confirm-email";
    static final String RESET = "reset-password";
    static final String PASSWORD_CHANGED = "password-changed";

    private static final Logger LOG = LoggerFactory.getLogger(RecoveryMailQueue.class);

    private final TaskExecutor executor;
    private final EmailSender sender;

    public RecoveryMailQueue(@Qualifier("authMailExecutor") TaskExecutor executor, EmailSender sender) {
        this.executor = executor;
        this.sender = sender;
    }

    public void afterCommit(String address, String kind, String token) {
        TransactionSynchronizationManager.registerSynchronization(new TransactionSynchronization() {
            @Override
            public void afterCommit() {
                submit(() -> sender.send(address, kind, token));
            }
        });
    }

    public void submit(Runnable work) {
        try {
            executor.execute(new FutureTask<Void>(work, null) {
                @Override
                protected void done() {
                    if (state() == Future.State.FAILED) {
                        // Transport and database exceptions can contain message bodies or addresses.
                        LOG.warn("An account recovery mail job failed");
                    }
                }
            });
        } catch (RejectedExecutionException ex) {
            LOG.warn("An account recovery mail job was not queued");
        }
    }
}
