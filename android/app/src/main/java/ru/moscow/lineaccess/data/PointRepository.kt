package ru.moscow.lineaccess.data

import kotlinx.serialization.json.Json
import retrofit2.Response
import ru.moscow.lineaccess.api.AccessPointsApi
import ru.moscow.lineaccess.api.model.AccessPoint
import ru.moscow.lineaccess.api.model.HourLoad
import ru.moscow.lineaccess.api.model.LoadProfile
import ru.moscow.lineaccess.api.model.NearestStop

sealed interface DetailResult<out T> {
    data class Data<T>(val value: T) : DetailResult<T>
    data class Error(val failure: CatalogResult.Failure) : DetailResult<Nothing>
}

class PointRepository internal constructor(
    private val api: AccessPointsApi?,
    private val json: Json
) {
    suspend fun getPoint(id: Long): DetailResult<AccessPoint> {
        val backend = api ?: return failure(CatalogError.NOT_CONFIGURED)
        val result = fetch { backend.getAccessPoint(id = id) }
        return if (result is DetailResult.Data && result.value.id != id) {
            failure(CatalogError.INVALID_RESPONSE)
        } else result
    }

    suspend fun getStops(id: Long): DetailResult<List<NearestStop>> {
        val backend = api ?: return failure(CatalogError.NOT_CONFIGURED)
        return fetch { backend.getNearestStops(id = id) }
    }

    suspend fun getLoad(id: Long): DetailResult<LoadProfile> {
        val backend = api ?: return failure(CatalogError.NOT_CONFIGURED)
        val result = fetch { backend.getLoad(id = id) }
        if (result is DetailResult.Data) {
            val profile = result.value
            val weekday = profile.weekday
            val weekend = profile.weekend
            val isUncalculated = weekday == null && weekend == null &&
                profile.thresholds == null && profile.calculatedAt == null
            val isCalculated = weekday != null && weekend != null &&
                profile.thresholds != null && profile.calculatedAt != null &&
                validHours(weekday) && validHours(weekend)
            if (!isUncalculated && !isCalculated) return failure(CatalogError.INVALID_RESPONSE)
        }
        return result
    }

    private fun validHours(hours: List<HourLoad>): Boolean =
        hours.map { it.hour } == (0..23).toList() &&
            hours.all { it.load.isFinite() && it.load >= 0 }

    private suspend fun <T> fetch(request: suspend () -> Response<T>): DetailResult<T> =
        catalogRequest(json, onFailure = { DetailResult.Error(it) }, onSuccess = { DetailResult.Data(it) }, request)

    private fun failure(reason: CatalogError) = DetailResult.Error(CatalogResult.Failure(reason))
}
