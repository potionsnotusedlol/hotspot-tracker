package ru.moscow.lineaccess.data

import java.lang.reflect.Type
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import okhttp3.ResponseBody
import retrofit2.Converter
import retrofit2.Retrofit
import ru.moscow.lineaccess.api.model.AccessPoint
import ru.moscow.lineaccess.api.model.PageOfAccessPoints

internal class PointContractCompatibility(private val json: Json) : Converter.Factory() {
    override fun responseBodyConverter(
        type: Type,
        annotations: Array<Annotation>,
        retrofit: Retrofit
    ): Converter<ResponseBody, *>? = when (type) {
        AccessPoint::class.java -> Converter<ResponseBody, AccessPoint> {
            json.decodeFromJsonElement(AccessPoint.serializer(), normalizePoint(readObject(it)))
        }
        PageOfAccessPoints::class.java -> Converter<ResponseBody, PageOfAccessPoints> {
            val page = readObject(it)
            val points = page["content"] as? JsonArray
                ?: throw SerializationException("Expected access-point list")
            val normalized = JsonObject(page + ("content" to JsonArray(points.map(::normalizePoint))))
            json.decodeFromJsonElement(PageOfAccessPoints.serializer(), normalized)
        }
        else -> null
    }

    private fun readObject(body: ResponseBody): JsonObject =
        body.use { json.parseToJsonElement(it.string()) } as? JsonObject
            ?: throw SerializationException("Expected an object")

    // В черновике chore/openapi изменились название округа и форма кратких сведений об остановке.
    private fun normalizePoint(element: JsonElement): JsonObject {
        val point = (element as? JsonObject)?.toMutableMap()
            ?: throw SerializationException("Expected an access point")
        if ("borough" !in point) point["admArea"]?.let { point["borough"] = it }
        val stop = point["nearestStop"] as? JsonObject
        val firstType = (stop?.get("types") as? JsonArray)?.firstOrNull()
        if (stop != null && "type" !in stop && firstType != null) {
            point["nearestStop"] = JsonObject(stop + ("type" to firstType))
        }
        return JsonObject(point)
    }
}
