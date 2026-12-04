package ru.moscow.lineaccess.data

import kotlinx.coroutines.test.runTest
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Test
import ru.moscow.lineaccess.api.model.TransportType
import ru.moscow.lineaccess.di.NetworkModule
import java.util.concurrent.TimeUnit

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
    fun loadsSelectedPointFromBothContractVersions() = runTest {
        for (area in listOf("borough", "admArea")) {
            server.enqueue(json("""
                {"id":1001,"name":"Точка","address":"Адрес","$area":"ЦАО","district":"Якиманка",
                 "location":{"lat":55.73,"lon":37.60},"status":"ACTIVE"}
            """))
            val point = (repository.getPoint(1001) as DetailResult.Data).value
            assertEquals("ЦАО", point.borough)
            val request = server.takeRequest(1, TimeUnit.SECONDS)!!
            assertEquals("/api/v1/access-points/1001", request.path)
            assertNull(request.getHeader("Authorization"))
        }
    }

    @Test
    fun rejectsDetailReturnedForADifferentPoint() = runTest {
        server.enqueue(json("""
            {"id":1001,"name":"Точка","address":"Адрес","borough":"ЦАО","district":"Якиманка",
             "location":{"lat":55.73,"lon":37.60},"status":"ACTIVE"}
        """))
        assertEquals(DetailResult.Error(CatalogResult.Failure(CatalogError.INVALID_RESPONSE)),
            repository.getPoint(1002))
    }

    @Test
    fun readsTransportTypesAndTreatsGuestDenialAsSignInRequired() = runTest {
        server.enqueue(json("""[{"id":17,"name":"Парк","types":["BUS","ELECTRIC_BUS"],"distanceM":120}]"""))
        val stop = (repository.getStops(1001) as DetailResult.Data).value.single()
        assertEquals(listOf(TransportType.BUS, TransportType.ELECTRIC_BUS), stop.types)
        assertEquals(120, stop.distanceM)
        assertEquals("/api/v1/access-points/1001/nearest-stops", server.takeRequest(1, TimeUnit.SECONDS)?.path)
        server.enqueue(MockResponse().setResponseCode(401).setHeader("Content-Type", "application/problem+json")
            .setBody("""{"type":"/problems/login-required","title":"Login required","status":401}"""))
        assertEquals(DetailResult.Error(CatalogResult.Failure(CatalogError.SIGN_IN_REQUIRED)),
            repository.getStops(1001))
    }

    @Test
    fun loadsDistinctDayProfilesAndPreservesMissingHours() = runTest {
        for (day in DayType.entries) {
            val hours = (0..23).joinToString(",") {
                """{"hour":$it,"load":${if (it == 2) "null" else "0.5"},"level":null}"""
            }
            server.enqueue(json("""{"dayType":"$day","hours":[$hours]}"""))
            val profile = (repository.getLoad(1001, day) as DetailResult.Data).value
            assertEquals(day, profile.dayType)
            assertNull(profile.hours[2].load)
            assertEquals(0.5, profile.hours[3].load)
            assertEquals(day.name, server.takeRequest(1, TimeUnit.SECONDS)?.requestUrl?.queryParameter("dayType"))
        }
        server.enqueue(json("""{"dayType":"WEEKDAY","hours":[]}"""))
        assertEquals(DetailResult.Error(CatalogResult.Failure(CatalogError.INVALID_RESPONSE)),
            repository.getLoad(1001, DayType.WEEKEND))
    }

    @Test
    fun projectsMapMarkerAndRejectsUnsupportedCoordinates() {
        val center = pointMapTile(0.0, 0.0)!!
        assertEquals(32768, center.x)
        assertEquals(32768, center.y)
        assertEquals(0f, center.markerX)
        assertEquals(0f, center.markerY)
        assertNull(pointMapTile(89.0, 37.0))
        assertNull(pointMapTile(Double.NaN, 0.0))
    }

    private fun json(body: String) = MockResponse().setHeader("Content-Type", "application/json").setBody(body)
}
