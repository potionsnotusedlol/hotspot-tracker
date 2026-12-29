import com.github.spotbugs.snom.Confidence
import com.github.spotbugs.snom.Effort
import org.gradle.api.artifacts.dsl.LockMode
import net.ltgt.gradle.errorprone.errorprone

// Build plugins resolve to the versions in buildscript-gradle.lockfile (see docs/ops/dependencies.md)
buildscript {
	configurations.classpath {
		resolutionStrategy.activateDependencyLocking()
	}
	dependencyLocking {
		lockMode = org.gradle.api.artifacts.dsl.LockMode.STRICT
	}
	// The plugins bring versions with known vulnerabilities (HIGH in Trivy); raise them to the nearest fixed ones
	dependencies {
		classpath(platform("com.fasterxml.jackson:jackson-bom:2.22.4"))
		constraints {
			classpath("com.google.guava:guava:33.7.2-jre")
			classpath("org.jsoup:jsoup:1.23.2")
		}
	}
}

plugins {
	java
	checkstyle
	jacoco
	pmd
	id("org.springframework.boot") version "4.1.4"
	id("io.spring.dependency-management") version "1.1.7"
	id("com.diffplug.spotless") version "8.11.0"
	id("com.github.spotbugs") version "6.5.13"
	id("net.ltgt.errorprone") version "5.2.0"
	id("org.owasp.dependencycheck") version "13.0.0"
	id("org.sonarqube") version "7.6.0.18749"
}

group = "ru.moscow.hotspot-tracker"
version = "0.0.1-SNAPSHOT"

java {
	toolchain {
		languageVersion = JavaLanguageVersion.of(25)
	}
}

repositories {
	mavenCentral()
}

// Every configuration resolves to the versions in gradle.lockfile; how to update it: docs/ops/dependencies.md
dependencyLocking {
	lockAllConfigurations()
	// A missing lock file fails the build instead of resolving any version
	lockMode = LockMode.STRICT
}

extra["springModulithVersion"] = "2.1.1"

dependencies {
	implementation("org.springframework.boot:spring-boot-starter-actuator")
	implementation("org.springframework.boot:spring-boot-starter-batch")
	implementation("org.springframework.boot:spring-boot-starter-data-jpa")
	implementation("org.springframework.boot:spring-boot-starter-data-redis")
	implementation("org.springframework.boot:spring-boot-starter-flyway")
	implementation("org.springframework.boot:spring-boot-starter-jdbc")
	implementation("org.springframework.boot:spring-boot-starter-mail")
	implementation("org.springframework.boot:spring-boot-starter-security")
	implementation("org.springframework.boot:spring-boot-starter-security-oauth2-client")
	implementation("org.springframework.boot:spring-boot-starter-security-oauth2-resource-server")
	implementation("org.springframework.boot:spring-boot-starter-thymeleaf")
	implementation("org.springframework.boot:spring-boot-starter-webmvc")
	implementation("org.bouncycastle:bcprov-jdk18on:1.87")
	implementation("org.flywaydb:flyway-database-postgresql")
	implementation("org.springframework.modulith:spring-modulith-observability-api")
	implementation("org.springframework.modulith:spring-modulith-starter-core")
	implementation("org.springframework.modulith:spring-modulith-starter-jpa")
	implementation("org.thymeleaf.extras:thymeleaf-extras-springsecurity6")
	implementation("org.apache.poi:poi:6.0.0")
	implementation("org.apache.poi:poi-ooxml:6.0.0")
	// The Telegram bot (FR-TG), without the Spring starters: they are built for Spring Boot 3.5
	implementation("org.telegram:telegrambots-client:10.4.0")
	implementation("org.telegram:telegrambots-longpolling:10.4.0")
	implementation("org.webjars:webjars-locator-core")
	implementation("org.webjars.npm:htmx.org:4.0.2")
	implementation("org.webjars.npm:chart.js:4.6.1")
	implementation("org.webjars:leaflet:1.9.4")
	implementation("org.webjars.npm:leaflet.markercluster:1.5.3")
	developmentOnly("org.springframework.boot:spring-boot-docker-compose")
	runtimeOnly("org.postgresql:postgresql")
	runtimeOnly("org.springframework.modulith:spring-modulith-actuator")
	runtimeOnly("org.springframework.modulith:spring-modulith-observability-core")
	runtimeOnly("org.springframework.modulith:spring-modulith-runtime")
	testImplementation("org.springframework.boot:spring-boot-starter-actuator-test")
	testImplementation("org.springframework.boot:spring-boot-starter-batch-test")
	testImplementation("org.springframework.boot:spring-boot-starter-data-jpa-test")
	testImplementation("org.springframework.boot:spring-boot-starter-data-redis-test")
	testImplementation("org.springframework.boot:spring-boot-starter-flyway-test")
	testImplementation("org.springframework.boot:spring-boot-starter-jdbc-test")
	testImplementation("org.springframework.boot:spring-boot-starter-security-oauth2-client-test")
	testImplementation("org.springframework.boot:spring-boot-starter-security-oauth2-resource-server-test")
	testImplementation("org.springframework.boot:spring-boot-starter-security-test")
	testImplementation("org.springframework.boot:spring-boot-starter-thymeleaf-test")
	testImplementation("org.springframework.boot:spring-boot-starter-webmvc-test")
	testImplementation("com.icegreen:greenmail:2.1.19") {
		// Spring Mail already supplies the separate Jakarta Mail API and Angus implementation.
		exclude(group = "org.eclipse.angus", module = "jakarta.mail")
	}
	testImplementation("org.springframework.boot:spring-boot-testcontainers")
	testImplementation("org.springframework.modulith:spring-modulith-starter-test")
	testImplementation("org.testcontainers:testcontainers-junit-jupiter")
	testImplementation("org.testcontainers:testcontainers-postgresql")
	testRuntimeOnly("org.junit.platform:junit-platform-launcher")
	errorprone("com.google.errorprone:error_prone_core:2.52.0")
}

dependencyManagement {
	imports {
		mavenBom("org.springframework.modulith:spring-modulith-bom:${property("springModulithVersion")}")
	}
}

// Templates and static files from client/ go into the jar: templates/ and static/ at the classpath root
tasks.processResources {
	from("../client/templates") { into("templates") }
	from("../client/static") { into("static") }
}

tasks.withType<Test> {
	useJUnitPlatform()
	// A developer's SMTP environment must not send real messages during a test run.
	// The SMTP integration suite sets its own localhost relay via DynamicPropertySource.
	systemProperty("spring.mail.host", "")
}

// Tests tagged "integration" (see AbstractIntegrationTest) need Docker for Testcontainers.
// "test" stays fast and Docker-free; "integrationTest" runs the tagged ones; "check" and "build" run both.
tasks.test {
	useJUnitPlatform {
		excludeTags("integration")
	}
}

val integrationTest by tasks.registering(Test::class) {
	description = "Runs the integration tests (Testcontainers, needs Docker)."
	group = "verification"
	// The lockout contract from master runs 30 real Argon2 checks at once.
	maxHeapSize = "1536m"
	// The lockout contract runs 30 real Argon2 checks at once (19 MiB each), plus Spring's test contexts.
	maxHeapSize = "1536m"
	testClassesDirs = sourceSets.test.get().output.classesDirs
	classpath = sourceSets.test.get().runtimeClasspath
	useJUnitPlatform {
		includeTags("integration")
	}
	shouldRunAfter(tasks.test)
}

tasks.check {
	dependsOn(integrationTest)
}

spotless {
	java {
		target("src/**/*.java")
		palantirJavaFormat("2.103.0")
		removeUnusedImports()
		trimTrailingWhitespace()
		endWithNewline()
	}
}

checkstyle {
	toolVersion = "14.4.0"
	configFile = file("config/checkstyle/checkstyle.xml")
	maxWarnings = 0
}

pmd {
	toolVersion = "7.29.0"
	isConsoleOutput = true
	ruleSets = emptyList()
	ruleSetFiles = files("config/pmd/ruleset.xml")
}

spotbugs {
	toolVersion = "4.10.5"
	effort = Effort.MAX
	reportLevel = Confidence.MEDIUM
	excludeFilter = file("config/spotbugs/exclude.xml")
}

// Tests are checked by Checkstyle and Error Prone; PMD and SpotBugs are for production code
tasks.named("pmdTest") { enabled = false }
tasks.named("spotbugsTest") { enabled = false }

tasks.withType<JavaCompile>().configureEach {
	options.errorprone.disableWarningsInGeneratedCode = true
}

jacoco {
	toolVersion = "0.8.16"
}

// Coverage comes from both test tasks; only the files that exist are read, so "test" alone still works
val jacocoExecutionData = fileTree(layout.buildDirectory.dir("jacoco")) {
	include("test.exec", "integrationTest.exec")
}

tasks.test {
	finalizedBy(tasks.jacocoTestReport)
}

integrationTest {
	finalizedBy(tasks.jacocoTestReport)
}

tasks.jacocoTestReport {
	dependsOn(tasks.test)
	mustRunAfter(integrationTest)
	executionData.setFrom(jacocoExecutionData)
	reports {
		xml.required = true
		html.required = true
	}
}

// NFR-MNT-01: 70% of lines for the service layer, 85% for authorization and the load model
tasks.jacocoTestCoverageVerification {
	dependsOn(tasks.test, integrationTest)
	executionData.setFrom(jacocoExecutionData)
	violationRules {
		rule {
			element = "CLASS"
			includes = listOf("ru.moscow.hotspot_tracker.*Service*")
			limit {
				counter = "LINE"
				minimum = "0.70".toBigDecimal()
			}
		}
		rule {
			element = "PACKAGE"
			includes = listOf("ru.moscow.hotspot_tracker.auth*", "ru.moscow.hotspot_tracker.load*")
			limit {
				counter = "LINE"
				minimum = "0.85".toBigDecimal()
			}
		}
	}
}

tasks.check {
	dependsOn(tasks.jacocoTestCoverageVerification)
}

// NFR-SEC-06: fail on known vulnerabilities with CVSS 7 or higher in what the application ships
dependencyCheck {
	failBuildOnCVSS = 7.0f
	scanConfigurations = listOf("runtimeClasspath")
	formats = listOf("HTML", "JSON")
	nvd {
		apiKey = System.getenv("NVD_API_KEY")
	}
}

sonar {
    properties {
        property("sonar.projectKey", "potionsnotusedlol_hotspot-tracker")
        property("sonar.organization", "potionsnotusedlol")
        // The entry point only starts Spring; tests cover the context, not main()
        property("sonar.coverage.exclusions", "**/MainApplication.java")
    }
}
