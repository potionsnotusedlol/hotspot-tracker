package ru.moscow.lineaccess.data

import java.util.concurrent.TimeUnit
import java.time.LocalDate
import java.time.OffsetDateTime
import kotlinx.coroutines.test.runTest
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import ru.moscow.lineaccess.api.model.TransportType
import ru.moscow.lineaccess.di.NetworkModule

class PointRepositoryTest {
    private val server = MockWebServer()
    private lateinit var repository: PointRepository

    @Before
    fun setUp() {
        server.start()
        repository = NetworkModule.pointRepository(server.url("/").toString())
    }

    @After
    fun tearDown() = server.shutdown()

    @Test
    fun loadsSelectedPointFromCurrentContract() = runTest {
        server.enqueue(json(pointBody()))
        val point = (repository.getPoint(1001) as DetailResult.Data).value
        assertEquals("ЦАО", point.admArea?.shortName)
        assertEquals("Якиманка", point.district?.name)
        assertEquals(LocalDate.of(2025, 6, 9), point.sourceUpdatedAt)
        val request = requireNotNull(server.takeRequest(1, TimeUnit.SECONDS))
        assertEquals("/api/v1/access-points/1001", request.path)
        assertNull(request.getHeader("Authorization"))
    }

    @Test
    fun acceptsPointWithoutKnownAreaOrDistrict() = runTest {
        server.enqueue(json(pointBody(area = "null", district = "null")))
        val point = (repository.getPoint(1001) as DetailResult.Data).value
        assertNull(point.admArea)
        assertNull(point.district)
    }

    @Test
    fun rejectsOldPointResponseAndDetailForDifferentId() = runTest {
        server.enqueue(json("""
            {"id":1001,"name":"Точка","address":"Адрес","borough":"ЦАО","district":"Якиманка",
             "location":{"lat":55.73,"lon":37.60},"status":"ACTIVE"}
        """))
        assertEquals(invalidResponse, repository.getPoint(1001))
        server.enqueue(json(pointBody()))
        assertEquals(invalidResponse, repository.getPoint(1002))
    }

    @Test
    fun readsTransportTypesAndTreatsGuestDenialAsSignInRequired() = runTest {
        server.enqueue(json("""
            [{"id":17,"name":"Парк","types":["BUS","ELECTRIC_BUS"],"distanceM":120,
              "location":{"lat":55.73,"lon":37.60},"routes":["А913"],"line":null,"exitName":null}]
        """))
        val stop = (repository.getStops(1001) as DetailResult.Data).value.single()
        assertEquals(setOf(TransportType.BUS, TransportType.ELECTRIC_BUS), stop.types)
        assertEquals(120, stop.distanceM)
        assertEquals("/api/v1/access-points/1001/nearest-stops",
            server.takeRequest(1, TimeUnit.SECONDS)?.requestUrl?.encodedPath)
        server.enqueue(loginRequired())
        assertEquals(signInRequired, repository.getStops(1001))
    }

    @Test
    fun loadsBothDayProfilesWithOneRequest() = runTest {
        server.enqueue(json(profileBody(hours(0.5), hours(1.5))))
        val profile = (repository.getLoad(1001) as DetailResult.Data).value
        val weekday = requireNotNull(profile.weekday)
        val weekend = requireNotNull(profile.weekend)
        assertEquals((0..23).toList(), weekday.map { it.hour })
        assertEquals((0..23).toList(), weekend.map { it.hour })
        assertEquals(0.5, weekday[3].load, 0.0001)
        assertEquals(1.5, weekend[3].load, 0.0001)
        assertEquals(OffsetDateTime.parse("2026-12-01T03:00:00Z"), profile.calculatedAt)
        val request = requireNotNull(server.takeRequest(1, TimeUnit.SECONDS))
        assertEquals("/api/v1/access-points/1001/load", request.requestUrl?.encodedPath)
        assertNull(request.requestUrl?.queryParameter("dayType"))
        assertNull(request.getHeader("Authorization"))
        assertEquals(1, server.requestCount)
    }

    @Test
    fun acceptsNotCalculatedLoadAndHandlesGuestDenial() = runTest {
        server.enqueue(json("""
            {"weekday":null,"weekend":null,"thresholds":null,"modelVersion":"1","calculatedAt":null}
        """))
        val profile = (repository.getLoad(1001) as DetailResult.Data).value
        assertNull(profile.weekday)
        assertNull(profile.weekend)
        server.enqueue(loginRequired())
        assertEquals(signInRequired, repository.getLoad(1001))
    }

    @Test
    fun rejectsOldAndIncompleteOrInvalidLoadProfiles() = runTest {
        val validHours = hours(0.5)
        for (body in listOf(
            """{"dayType":"WEEKDAY","hours":$validHours}""",
            profileBody(validHours, "null"),
            profileBody(hours(0.5, 0..22), validHours),
            profileBody(hours(0.5, 23 downTo 0), validHours),
            profileBody(hours(-1.0), validHours),
            profileBody(validHours, validHours).replace("2026-12-01T03:00:00Z", "invalid-date")
        )) {
            server.enqueue(json(body))
            assertEquals(invalidResponse, repository.getLoad(1001))
        }
    }

    private fun pointBody(
        area: String = """{"id":1,"name":"Центральный административный округ","shortName":"ЦАО"}""",
        district: String = """{"id":11,"name":"Якиманка"}"""
    ) = """
        {"id":1001,"name":"Точка","address":"Адрес","admArea":$area,"district":$district,
         "location":{"lat":55.73,"lon":37.60},"status":"ACTIVE","accessPointCount":1,
         "coverageRadiusM":50,"externalId":"276298117","networkName":"Moscow_WiFi_Free",
         "accessType":"открытая сеть","sourceUpdatedAt":"2025-06-09"}
    """.trimIndent()

    private fun hours(load: Double, range: IntProgression = 0..23) = range.joinToString(",", "[", "]") {
        """{"hour":$it,"load":$load,"level":"LOW"}"""
    }

    private fun profileBody(weekday: String, weekend: String) = """
        {"weekday":$weekday,"weekend":$weekend,"thresholds":{"lowMax":18.0,"mediumMax":55.0},
         "modelVersion":"1","calculatedAt":"2026-12-01T03:00:00Z"}
    """.trimIndent()

    private fun loginRequired() = MockResponse().setResponseCode(401)
        .setHeader("Content-Type", "application/problem+json")
        .setBody("""{"type":"/problems/login-required","title":"Login required","status":401}""")

    private val invalidResponse = DetailResult.Error(CatalogResult.Failure(CatalogError.INVALID_RESPONSE))
    private val signInRequired = DetailResult.Error(CatalogResult.Failure(CatalogError.SIGN_IN_REQUIRED))

    private fun json(body: String) = MockResponse().setHeader("Content-Type", "application/json").setBody(body)
}
