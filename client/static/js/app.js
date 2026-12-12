// Application setup
document.addEventListener('DOMContentLoaded', function() {
    console.log('App initialized');

    // htmx injects its own <style> by default, and the CSP forbids it.
    // Indicator styles live in components.css. The default swap (innerHTML) is already set by htmx
    htmx.config.includeIndicatorCSS = false;

    // Send the CSRF token with every htmx request
    document.body.addEventListener('htmx:config:request', function(event) {
        const token = document.querySelector('meta[name="_csrf"]')?.getAttribute('content');
        const header = document.querySelector('meta[name="_csrf_header"]')?.getAttribute('content');

        if (token && header) {
            event.detail.ctx.request.headers[header] = token;
        }
    });

    // Clear the chat input after a successful send
    document.body.addEventListener('htmx:after:request', function(event) {
        // htmx 4 dispatches the event on the element that started the request
        const form = event.target;
        const response = event.detail.ctx.response;
        if (form.classList.contains('chat-form') && response && response.status < 400) {
            // The CSP does not allow hx-on for this, so it is done here
            form.reset();
        }
    });
});

// Shows a message for 3 seconds. type: 'info', 'success', 'error' or 'warning'
function showNotification(message, type = 'info') {
    const notification = document.createElement('div');
    notification.className = `notification notification-${type}`;
    notification.textContent = message;
    document.body.appendChild(notification);

    setTimeout(() => {
        notification.remove();
    }, 3000);
}
