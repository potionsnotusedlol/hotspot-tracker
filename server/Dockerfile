# Image of the API server. Build context: the repository root, so the build can also read
# client/ (web templates and static files) next to server/. Files sent to the build are
# listed in server/Dockerfile.dockerignore.
#   docker build -f server/Dockerfile -t hotspot-server .
# Base images are pinned by exact version and digest: change the tag and the digest together.

# Gradle dependency cache that the build reads instead of downloading (GRADLE_RO_DEP_CACHE):
# a directory with modules-2 inside. Empty by default. CI passes the cache of the runner with
#   docker build --build-context gradle-ro-cache=<dir> ...
# so the image build doesn't download hundreds of files from Maven Central on every run.
FROM scratch AS gradle-ro-cache

# Build stage: compiles the application and splits the jar into layers
FROM eclipse-temurin:25.0.5.1_2-jdk-alpine-3.24@sha256:22edbb1021420ae6e248519d1af07577742314d67d4c60fcbb2e285b7e47fa78 AS build
WORKDIR /workspace/server

# Extra Gradle/JVM options for the build, e.g. a proxy or -Djava.net.preferIPv4Stack=true
# on a network without IPv6 (pass with --build-arg GRADLE_OPTS=...)
ARG GRADLE_OPTS=""

# The wrapper, the build scripts and the dependency lock files change rarely, so this layer is cached between builds
COPY server/gradlew server/settings.gradle.kts server/build.gradle.kts server/gradle.lockfile server/buildscript-gradle.lockfile ./
COPY server/gradle gradle
RUN --mount=type=cache,target=/root/.gradle ./gradlew --no-daemon --console=plain --version

# Web templates and static files, at ../client as in the repository
COPY client /workspace/client
COPY server/src src
RUN --mount=type=cache,target=/root/.gradle \
    --mount=type=bind,from=gradle-ro-cache,target=/gradle-ro-cache \
    if [ -d /gradle-ro-cache/modules-2 ]; then export GRADLE_RO_DEP_CACHE=/gradle-ro-cache; fi \
    && ./gradlew --no-daemon --console=plain bootJar \
    && jar="$(find build/libs -maxdepth 1 -name '*.jar' ! -name '*-plain.jar')" \
    && java -Djarmode=tools -jar "$jar" extract --layers --destination /extracted \
    && mv "/extracted/application/$(basename "$jar")" /extracted/application/app.jar

# Runtime stage: JRE only, non-root user
FROM eclipse-temurin:25.0.5.1_2-jre-alpine-3.24@sha256:69c2a26e9894016e274c880fa542956d005b3755f84db765145185e87405bd89
# The Temurin image is pinned, but Alpine fixes vulnerabilities between its releases:
# install the fixed packages so that the image scan reports only issues without a fix
RUN apk upgrade --no-cache \
    && addgroup -S -g 10001 app && adduser -S -D -H -u 10001 -G app -h /app app
WORKDIR /app

# Least frequently changed layers first, so a code change rebuilds only the last one
COPY --from=build --chown=app:app /extracted/dependencies/ ./
COPY --from=build --chown=app:app /extracted/spring-boot-loader/ ./
COPY --from=build --chown=app:app /extracted/snapshot-dependencies/ ./
COPY --from=build --chown=app:app /extracted/application/ ./

LABEL org.opencontainers.image.source="https://github.com/potionsnotusedlol/hotspot-tracker" \
      org.opencontainers.image.description="Wi-Fi Moscow API server"

USER 10001:10001
EXPOSE 8080

# Override in the container environment to tune the JVM
ENV JAVA_TOOL_OPTIONS="-XX:MaxRAMPercentage=75"

# Healthy only when the actuator reports UP (the database and Redis checks are included)
HEALTHCHECK --interval=15s --timeout=3s --start-period=60s --retries=5 \
    CMD wget -q --spider http://127.0.0.1:8080/actuator/health || exit 1

ENTRYPOINT ["java", "-jar", "/app/app.jar"]
