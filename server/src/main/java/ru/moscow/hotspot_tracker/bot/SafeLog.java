package ru.moscow.hotspot_tracker.bot;

/**
 * Keeps the text of a user out of the log: the message of an exception may quote it, so only the type of the
 * exception and its stack trace are logged.
 */
final class SafeLog {

    private SafeLog() {}

    static RuntimeException withoutMessage(Throwable failure) {
        RuntimeException safe = new IllegalStateException(failure.getClass().getName());
        safe.setStackTrace(failure.getStackTrace());
        return safe;
    }
}
