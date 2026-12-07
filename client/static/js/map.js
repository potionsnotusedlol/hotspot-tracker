// Maps (Leaflet): the access point card and the clustered map. Data comes from data attributes and a JSON response

// Color by load level. The level is also shown as text (legend and table), not only as color
const LOAD_COLORS = {
    LOW: '#27ae60',
    MEDIUM: '#f39c12',
    HIGH: '#e74c3c'
};

// Center of Moscow, used before any points are loaded
const MOSCOW_CENTER = [55.7558, 37.6173];

function createMap(element) {
    const map = L.map(element);

    L.tileLayer('https://{s}.tile.openstreetmap.org/{z}/{x}/{y}.png', {
        attribution: '© OpenStreetMap contributors',
        maxZoom: 19
    }).addTo(map);

    return map;
}

// Access point card: one marker at the point's coordinates
function initPointMap(element) {
    const lat = Number(element.dataset.lat);
    const lon = Number(element.dataset.lon);

    const map = createMap(element).setView([lat, lon], 16);
    // Tooltip content is HTML when passed as a string, so the name is set as text instead
    const label = document.createElement('span');
    label.textContent = element.dataset.name;
    L.marker([lat, lon]).addTo(map).bindTooltip(label);
}

// Catalog map: points are grouped into clusters, and the color shows the load
function initClusterMap(element) {
    const map = createMap(element).setView(MOSCOW_CENTER, 11);
    const clusters = L.markerClusterGroup();
    map.addLayer(clusters);

    // Element that shows how many points are on the map
    const counter = document.getElementById(element.dataset.counter);

    fetch(element.dataset.source, { headers: { Accept: 'application/json' }, credentials: 'same-origin' })
        .then(function(response) {
            if (!response.ok) {
                throw new Error('HTTP ' + response.status);
            }
            return response.json();
        })
        .then(function(points) {
            points.forEach(function(point) {
                const marker = L.circleMarker([point.latitude, point.longitude], {
                    radius: 7,
                    color: '#ffffff',
                    weight: 1,
                    fillColor: LOAD_COLORS[point.loadLevel],
                    fillOpacity: 0.9
                });

                marker.bindPopup(buildPopup(point));
                clusters.addLayer(marker);
            });

            if (counter) {
                counter.textContent = 'Точек на карте: ' + points.length;
            }
        })
        .catch(function() {
            showNotification('Не удалось загрузить точки для карты', 'error');
        });
}

// The popup is built through the DOM so that the point name is never treated as HTML
function buildPopup(point) {
    const box = document.createElement('div');

    const title = document.createElement('strong');
    title.textContent = point.name;
    box.appendChild(title);

    const link = document.createElement('a');
    link.href = '/access-points/' + encodeURIComponent(point.id);
    link.textContent = 'Открыть карточку';
    box.appendChild(document.createElement('br'));
    box.appendChild(link);

    return box;
}

// Initializes the maps inside root. Each map is created once
function initMaps(root = document) {
    root.querySelectorAll('[data-map="point"]').forEach(function(element) {
        if (!element.dataset.ready) {
            element.dataset.ready = 'true';
            initPointMap(element);
        }
    });

    root.querySelectorAll('[data-map="cluster"]').forEach(function(element) {
        if (!element.dataset.ready) {
            element.dataset.ready = 'true';
            initClusterMap(element);
        }
    });
}

document.addEventListener('DOMContentLoaded', function() {
    initMaps();
});

document.body.addEventListener('htmx:after:settle', function(event) {
    initMaps(event.target);
});
