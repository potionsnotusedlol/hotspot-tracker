# Third-party browser libraries

Copied unchanged from the WebJars packages of the same versions. The server embeds them into the
binary and serves them under `/webjars/`, so the pages need no external CDN.

| Library | Version | License | Copyright |
|---|---|---|---|
| htmx | 4.0.2 | Zero-Clause BSD | htmx contributors |
| Chart.js | 4.6.1 | MIT | Chart.js Contributors |
| Leaflet | 1.9.4 | BSD 2-Clause | Vladimir Agafonkin, CloudMade |
| Leaflet.markercluster | 1.5.3 | MIT | David Leaver |

To update a library, replace its directory with the new version and change the paths in
`client/templates/layout/base.html`.
