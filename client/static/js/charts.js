// Charts (Chart.js). The CSP forbids inline scripts, so the data comes from data attributes

// ctx is the canvas element, labels are the X axis labels, data are the values, label is the series name
function createLineChart(ctx, labels, data, label) {
    return new Chart(ctx, {
        type: 'line',
        data: {
            labels: labels,
            datasets: [{
                label: label,
                data: data,
                borderColor: '#0066cc',
                backgroundColor: 'rgba(0, 102, 204, 0.1)',
                fill: true,
                tension: 0.4
            }]
        },
        options: {
            responsive: true,
            plugins: {
                legend: {
                    display: true,
                    position: 'top'
                }
            },
            scales: {
                y: {
                    beginAtZero: true
                }
            }
        }
    });
}

function createBarChart(ctx, labels, data, label) {
    return new Chart(ctx, {
        type: 'bar',
        data: {
            labels: labels,
            datasets: [{
                label: label,
                data: data,
                backgroundColor: '#0066cc'
            }]
        },
        options: {
            responsive: true,
            plugins: {
                legend: {
                    display: true,
                    position: 'top'
                }
            },
            scales: {
                y: {
                    beginAtZero: true
                }
            }
        }
    });
}

// Draws every chart inside root: the whole page or a fragment swapped in by htmx
function initCharts(root = document) {
    root.querySelectorAll('canvas[data-chart]').forEach(function(canvas) {
        if (Chart.getChart(canvas)) {
            // Already drawn
            return;
        }

        // Labels are separated by '|', values by ','
        const labels = canvas.dataset.labels.split('|');
        const values = canvas.dataset.values.split(',').map(Number);

        if (canvas.dataset.chart === 'bar') {
            createBarChart(canvas, labels, values, canvas.dataset.label || '');
        } else {
            createLineChart(canvas, labels, values, canvas.dataset.label || '');
        }
    });
}

document.addEventListener('DOMContentLoaded', function() {
    initCharts();
});

document.body.addEventListener('htmx:after:settle', function(event) {
    // Draw the charts that came with the swapped fragment
    initCharts(event.target);
});
