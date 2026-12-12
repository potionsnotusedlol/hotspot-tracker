package ru.moscow.lineaccess.data

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import retrofit2.Response
import retrofit2.http.GET
import retrofit2.http.Header
import retrofit2.http.Path
import retrofit2.http.Query
import ru.moscow.lineaccess.api.AccessPointsApi
import ru.moscow.lineaccess.api.model.AccessPoint
import ru.moscow.lineaccess.api.model.TransportType

sealed interface DetailResult<out T> {
    data class Data<T>(val value: T) : DetailResult<T>
    data class Error(val failure: CatalogResult.Failure) : DetailResult<Nothing>
}

@Serializable
data class NearbyStop(val name: String, val types: List<TransportType>, val distanceM: Int)

@Serializable
enum class DayType { WEEKDAY, WEEKEND }

@Serializable
data class HourEstimate(val hour: Int, val load: Double?)

@Serializable
data class LoadProfile(val dayType: DayType, val hours: List<HourEstimate>)

// Эти два запроса описаны в chore/openapi и пока отсутствуют в контракте master.
internal interface PointDetailsApi {
    @GET("api/v1/access-points/{id}/nearest-stops")
    suspend fun nearestStops(
        @Path("id") id: Long,
        @Header("Authorization") authorization: String?
    ): Response<List<NearbyStop>>

    @GET("api/v1/access-points/{id}/load")
    suspend fun hourlyLoad(
        @Path("id") id: Long,
        @Query("dayType") day: DayType,
        @Header("Authorization") authorization: String?
    ): Response<LoadProfile>
}

class PointRepository internal constructor(
    private val catalogApi: AccessPointsApi?,
    private val detailsApi: PointDetailsApi?,
    private val json: Json,
    private val mockAuthorization: String?
) {
    suspend fun getPoint(id: Long): DetailResult<AccessPoint> {
        val api = catalogApi ?: return failure(CatalogError.NOT_CONFIGURED)
        val result = fetch { api.getAccessPoint(id) }
        return if (result is DetailResult.Data && result.value.id != id) {
            failure(CatalogError.INVALID_RESPONSE)
        } else result
    }

    suspend fun getStops(id: Long): DetailResult<List<NearbyStop>> {
        val api = detailsApi ?: return failure(CatalogError.NOT_CONFIGURED)
        return fetch { api.nearestStops(id, mockAuthorization) }
    }

    suspend fun getLoad(id: Long, day: DayType): DetailResult<LoadProfile> {
        val api = detailsApi ?: return failure(CatalogError.NOT_CONFIGURED)
        val result = fetch { api.hourlyLoad(id, day, mockAuthorization) }
        if (result is DetailResult.Data) {
            val profile = result.value
            if (profile.dayType != day || profile.hours.size != 24 ||
                profile.hours.map { it.hour }.toSet() != (0..23).toSet() ||
                profile.hours.any { it.load?.let { load -> !load.isFinite() || load < 0 } == true }) {
                return failure(CatalogError.INVALID_RESPONSE)
            }
        }
        return result
    }

    private suspend fun <T> fetch(request: suspend () -> Response<T>): DetailResult<T> =
        catalogRequest(json, onFailure = { DetailResult.Error(it) }, onSuccess = { DetailResult.Data(it) }, request)

    private fun failure(reason: CatalogError) = DetailResult.Error(CatalogResult.Failure(reason))
}
