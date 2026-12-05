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
import ru.moscow.lineaccess.api.model.AccessPointStatus
import ru.moscow.lineaccess.api.model.GeoPoint
import ru.moscow.lineaccess.api.model.TransportType
import ru.moscow.lineaccess.data.CatalogError
import ru.moscow.lineaccess.data.CatalogResult
import ru.moscow.lineaccess.data.DayType
import ru.moscow.lineaccess.data.DetailResult
import ru.moscow.lineaccess.data.HourEstimate
import ru.moscow.lineaccess.data.LoadProfile
import ru.moscow.lineaccess.data.NearbyStop
import ru.moscow.lineaccess.data.PointSummary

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
                            stops = DetailResult.Data(listOf(NearbyStop("Парк", listOf(TransportType.BUS), 130))),
                            weekday = profile(DayType.WEEKDAY),
                            weekend = profile(DayType.WEEKEND)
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

    private fun profile(day: DayType) = DetailResult.Data(
        LoadProfile(day, (0..23).map { HourEstimate(it, if (it == 2) null else it.toDouble()) })
    )

    private val point = AccessPoint(
        id = 1001, name = "Точка у парка", address = "Крымский Вал, 9с9",
        borough = "ЦАО", district = "Якиманка", location = GeoPoint(55.731513, 37.603104),
        status = AccessPointStatus.ACTIVE
    )
}
