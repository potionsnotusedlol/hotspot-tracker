package ru.moscow.lineaccess.ui

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import javax.inject.Inject
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import ru.moscow.lineaccess.api.model.AccessPoint
import ru.moscow.lineaccess.data.CatalogError
import ru.moscow.lineaccess.data.DayType
import ru.moscow.lineaccess.data.DetailResult
import ru.moscow.lineaccess.data.LoadProfile
import ru.moscow.lineaccess.data.MapTile
import ru.moscow.lineaccess.data.NearbyStop
import ru.moscow.lineaccess.data.PointMapTiles
import ru.moscow.lineaccess.data.PointRepository

data class PointDetailState(
    val id: Long? = null,
    val point: DetailResult<AccessPoint>? = null,
    val stops: DetailResult<List<NearbyStop>>? = null,
    val weekday: DetailResult<LoadProfile>? = null,
    val weekend: DetailResult<LoadProfile>? = null,
    val canRetry: Boolean = false
)

@HiltViewModel
class PointDetailViewModel @Inject constructor(
    private val repository: PointRepository,
    private val tiles: PointMapTiles
) : ViewModel() {
    private val mutableState = MutableStateFlow(PointDetailState())
    val state = mutableState.asStateFlow()
    private var request: Job? = null

    fun open(id: Long) {
        if (state.value.id != id) load(id)
    }

    fun close() {
        request?.cancel()
        mutableState.value = PointDetailState()
    }

    fun retry() {
        val current = state.value
        if (current.canRetry) current.id?.let(::load)
    }

    internal suspend fun loadMap(tile: MapTile) = tiles.load(tile)

    private fun load(id: Long) {
        request?.cancel()
        mutableState.value = PointDetailState(id = id)
        request = viewModelScope.launch {
            val point = repository.getPoint(id)
            mutableState.update { it.copy(point = point) }
            if (point is DetailResult.Data) coroutineScope {
                launch {
                    val stops = repository.getStops(id)
                    mutableState.update { it.copy(stops = stops) }
                }
                launch {
                    val weekday = repository.getLoad(id, DayType.WEEKDAY)
                    mutableState.update { it.copy(weekday = weekday) }
                }
                launch {
                    val weekend = repository.getLoad(id, DayType.WEEKEND)
                    mutableState.update { it.copy(weekend = weekend) }
                }
            }
            val current = state.value
            val failures = listOf(current.point, current.stops, current.weekday, current.weekend)
                .filterIsInstance<DetailResult.Error>().map { it.failure }
            if (failures.any { it.reason in retryableErrors }) {
                delay(failures.maxOf { it.retryAfterSeconds } * 1_000L)
                mutableState.update { it.copy(canRetry = true) }
            }
        }
    }

    private companion object {
        val retryableErrors = setOf(
            CatalogError.NETWORK, CatalogError.SERVER, CatalogError.RATE_LIMIT, CatalogError.INVALID_RESPONSE
        )
    }
}
