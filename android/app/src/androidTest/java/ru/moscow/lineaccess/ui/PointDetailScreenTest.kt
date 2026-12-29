package ru.moscow.lineaccess.ui

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import org.junit.Rule
import org.junit.Test
import ru.moscow.lineaccess.api.model.AccessPoint
import ru.moscow.lineaccess.api.model.LoadProfile
import ru.moscow.lineaccess.api.model.NearestStop
import ru.moscow.lineaccess.data.CatalogError
import ru.moscow.lineaccess.data.CatalogResult
import ru.moscow.lineaccess.data.DetailResult
import ru.moscow.lineaccess.data.PointSummary
import ru.moscow.lineaccess.di.NetworkModule

class PointDetailScreenTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun opensCardFromCatalogAndReturns() {
        compose.setContent {
            LineAccessTheme {
                var selected by remember { mutableStateOf<Long?>(null) }
                if (selected == point.id) {
                    PointDetailScreen(
                        state = PointDetailState(
                            id = point.id,
                            point = DetailResult.Data(point),
                            stops = DetailResult.Data(listOf(stop)),
                            load = DetailResult.Data(profile)
                        ),
                        onBack = { selected = null },
                        onRetry = {},
                        loadMap = { null }
                    )
                } else {
                    val points = listOf(PointSummary(point.id, point.name, point.address))
                    CatalogScreen(CatalogUiState(CatalogResult.Count(1, points)), false,
                        onOpenPoint = { selected = it }, onRefresh = {})
                }
            }
        }
        compose.onNodeWithText(point.name).performScrollTo().performClick()
        compose.onNodeWithText("Основные данные").assertIsDisplayed()
        compose.onNodeWithText("ЦАО").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Якиманка").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Открыть на карте").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Парк · 130 м").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Будни").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Выходные").performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("‹ К каталогу").performScrollTo().performClick()
        compose.onNodeWithText("Wi-Fi Москвы").assertIsDisplayed()
    }

    @Test
    fun keepsPublicFactsVisibleWhenProtectedSectionsRequireSignIn() {
        val protected = DetailResult.Error(CatalogResult.Failure(CatalogError.SIGN_IN_REQUIRED))
        compose.setContent {
            LineAccessTheme {
                PointDetailScreen(
                    PointDetailState(point = DetailResult.Data(point), stops = protected),
                    onBack = {}, onRetry = {}, loadMap = { null }
                )
            }
        }
        compose.onNodeWithText(point.address).performScrollTo().assertIsDisplayed()
        compose.onNodeWithText("Раздел доступен после входа.").performScrollTo().assertIsDisplayed()
    }

    private fun hours(load: Double) = (0..23).joinToString(",", "[", "]") {
        """{"hour":$it,"load":$load,"level":"LOW"}"""
    }

    private val profile = NetworkModule.json.decodeFromString<LoadProfile>("""
        {"weekday":${hours(3.0)},"weekend":${hours(5.0)},
         "thresholds":{"lowMax":18.0,"mediumMax":55.0},"modelVersion":"1",
         "calculatedAt":"2026-12-01T03:00:00Z"}
    """)

    private val stop = NetworkModule.json.decodeFromString<NearestStop>("""
        {"id":17,"name":"Парк","types":["BUS"],"distanceM":130,"location":{"lat":55.73,"lon":37.60},
         "routes":["А913"],"line":null,"exitName":null}
    """)

    private val point = NetworkModule.json.decodeFromString<AccessPoint>("""
        {"id":1001,"name":"Точка у парка","address":"Крымский Вал, 9с9",
         "admArea":{"id":1,"name":"Центральный административный округ","shortName":"ЦАО"},
         "district":{"id":11,"name":"Якиманка"},"location":{"lat":55.731513,"lon":37.603104},
         "status":"ACTIVE","accessPointCount":1,"coverageRadiusM":50,
         "externalId":"276298117","networkName":"Moscow_WiFi_Free","accessType":"открытая сеть",
         "sourceUpdatedAt":"2025-06-09"}
    """)
}
