# Server dependencies

The server build (`server/`) accepts only the dependency versions and the files recorded in the repository:

| File | What it records | What fails without a matching entry |
|---|---|---|
| `server/gradle.lockfile` | Resolved versions of every configuration, transitive ones included | A dependency that resolves to another version, or a new one |
| `server/buildscript-gradle.lockfile` | Resolved versions of the build plugins | The same, for plugins |
| `server/gradle/verification-metadata.xml` | SHA-256 of every downloaded file (`.jar`, `.pom`, `.module`) | A file whose checksum differs, or a file that is not listed |
| `server/gradle/wrapper/gradle-wrapper.properties` | SHA-256 of the Gradle distribution (`distributionSha256Sum`) | A different Gradle archive |

The build stops with `failed verification` or `not part of the dependency lock state`. Don't edit these files by hand, and don't add `trust` entries to get past the error: regenerate them as described below and review the diff.

Sources and Javadoc jars are not verified: only IDEs download them. The other Gradle builds (`client/`, `tgbot/`, `android/`, `ops/testdata-generator/`) don't use these checks yet.

## Adding or updating a dependency or plugin

1. Change the version in `server/build.gradle.kts`.
2. From `server/`, regenerate the files in one run, with an empty Gradle home:

   ```bash
   GRADLE_USER_HOME="$(mktemp -d)" ./gradlew --write-verification-metadata sha256 --write-locks dependencies buildEnvironment build
   ```

   `dependencies` and `buildEnvironment` resolve every configuration and the plugins; `build` resolves the tools that download their own files (Spotless, Error Prone, PMD, SpotBugs, JaCoCo). The empty Gradle home matters: with a filled cache Gradle doesn't read parent POMs and BOMs again, so their checksums are not written, and the build then fails on a clean CI runner. The run downloads Gradle and all dependencies again, and `build` needs Docker for the tests.
3. Check the diff: only the dependencies you meant to change, and their transitive dependencies, should change. Gradle keeps old checksums in `verification-metadata.xml`; entries of versions no longer used can be removed in the same change.
4. Commit the three files together with `build.gradle.kts`.

Merging `master` into a branch with its own dependency changes can conflict in these files. Take the version from `master`, then repeat step 2.

## Updating Gradle

```bash
./gradlew wrapper --gradle-version <VERSION> --gradle-distribution-sha256-sum <SHA-256>
```

Take the checksum of the `-bin.zip` distribution from <https://gradle.org/release-checksums/>. Run the command twice: the second run updates the wrapper files with the new Gradle.
