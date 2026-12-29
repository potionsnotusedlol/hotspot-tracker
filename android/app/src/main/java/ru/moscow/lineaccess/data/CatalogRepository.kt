package ru.moscow.lineaccess.data

import java.io.IOException
import java.time.format.DateTimeParseException
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import retrofit2.Response
import ru.moscow.lineaccess.api.AccessPointsApi
import ru.moscow.lineaccess.api.model.Problem

fun interface CatalogRepository {
    suspend fun getPointCount(): CatalogResult
}

sealed interface CatalogResult {
    data class Count(val value: Long, val points: List<PointSummary> = emptyList()) : CatalogResult
    data class Failure(val reason: CatalogError, val retryAfterSeconds: Int = 0) : CatalogResult
}

data class PointSummary(val id: Long, val name: String, val address: String)

enum class CatalogError {
    NETWORK, INVALID_REQUEST, SIGN_IN_REQUIRED, SESSION_EXPIRED, RATE_LIMIT, INVALID_RESPONSE,
    SERVER, NOT_CONFIGURED, NOT_FOUND
}

internal class NetworkCatalogRepository(
    private val api: AccessPointsApi,
    private val json: Json
) : CatalogRepository {
    override suspend fun getPointCount(): CatalogResult = catalogRequest(
        json = json,
        onFailure = { it },
        onSuccess = { page ->
            val total = page.totalElements
            if (total == null || total < 0) CatalogResult.Failure(CatalogError.INVALID_RESPONSE)
            else CatalogResult.Count(total, page.content.map {
                PointSummary(it.id, it.name, it.address)
            })
        },
        request = { api.searchAccessPoints(page = 0, size = 20) }
    )
}

internal suspend fun <T, R> catalogRequest(
    json: Json,
    onFailure: (CatalogResult.Failure) -> R,
    onSuccess: (T) -> R,
    request: suspend () -> Response<T>
): R = try {
    val response = request()
    if (response.isSuccessful) {
        response.body()?.let(onSuccess) ?: onFailure(CatalogResult.Failure(CatalogError.INVALID_RESPONSE))
    } else {
        val problem = response.errorBody()?.use { body ->
            if (body.contentType()?.subtype != "problem+json") return@use null
            try {
                json.decodeFromString<Problem>(body.string())
            } catch (_: SerializationException) {
                null
            }
        }
        val reason = when (response.code()) {
            400 -> CatalogError.INVALID_REQUEST
            401 -> if (problem?.type == "/problems/token-invalid") CatalogError.SESSION_EXPIRED
                else CatalogError.SIGN_IN_REQUIRED
            403 -> CatalogError.SIGN_IN_REQUIRED
            404 -> CatalogError.NOT_FOUND
            429 -> CatalogError.RATE_LIMIT
            else -> CatalogError.SERVER
        }
        val retryAfter = if (reason == CatalogError.RATE_LIMIT) {
            response.headers()["Retry-After"]?.toIntOrNull()?.coerceAtLeast(0) ?: 0
        } else 0
        onFailure(CatalogResult.Failure(reason, retryAfter))
    }
} catch (_: IOException) {
    onFailure(CatalogResult.Failure(CatalogError.NETWORK))
} catch (_: SerializationException) {
    onFailure(CatalogResult.Failure(CatalogError.INVALID_RESPONSE))
} catch (_: DateTimeParseException) {
    onFailure(CatalogResult.Failure(CatalogError.INVALID_RESPONSE))
}
