package ru.moscow.lineaccess.di

import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import java.net.URI
import java.time.LocalDate
import java.time.OffsetDateTime
import java.util.concurrent.TimeUnit
import javax.inject.Named
import javax.inject.Singleton
import kotlinx.serialization.json.Json
import kotlinx.serialization.modules.SerializersModule
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import retrofit2.Retrofit
import retrofit2.converter.kotlinx.serialization.asConverterFactory
import ru.moscow.lineaccess.BuildConfig
import ru.moscow.lineaccess.api.AccessPointsApi
import ru.moscow.lineaccess.api.infrastructure.LocalDateAdapter
import ru.moscow.lineaccess.api.infrastructure.OffsetDateTimeAdapter
import ru.moscow.lineaccess.data.CatalogError
import ru.moscow.lineaccess.data.CatalogRepository
import ru.moscow.lineaccess.data.CatalogResult
import ru.moscow.lineaccess.data.NetworkCatalogRepository
import ru.moscow.lineaccess.data.PointRepository

@Module
@InstallIn(SingletonComponent::class)
object NetworkModule {
    internal val json = Json {
        ignoreUnknownKeys = true
        serializersModule = SerializersModule {
            contextual(LocalDate::class, LocalDateAdapter)
            contextual(OffsetDateTime::class, OffsetDateTimeAdapter)
        }
    }

    @Provides
    @Named("baseUrl")
    fun baseUrl(): String = BuildConfig.API_BASE_URL

    @Provides
    @Singleton
    fun catalogRepository(@Named("baseUrl") baseUrl: String): CatalogRepository {
        if (baseUrl.isEmpty()) {
            return CatalogRepository { CatalogResult.Failure(CatalogError.NOT_CONFIGURED) }
        }
        return NetworkCatalogRepository(retrofit(baseUrl).create(AccessPointsApi::class.java), json)
    }

    @Provides
    @Singleton
    fun pointRepository(@Named("baseUrl") baseUrl: String): PointRepository {
        val localMock = BuildConfig.CARD_MOCK_AUTH && URI(baseUrl).host in setOf("10.0.2.2", "127.0.0.1")
        val backend = baseUrl.takeIf { it.isNotEmpty() }
            ?.let { retrofit(it, localMock).create(AccessPointsApi::class.java) }
        return PointRepository(backend, json)
    }

    private fun retrofit(baseUrl: String, mockAuthorization: Boolean = false): Retrofit {
        val client = OkHttpClient.Builder().callTimeout(15, TimeUnit.SECONDS)
        if (mockAuthorization) {
            client.addInterceptor { chain ->
                val request = chain.request()
                val path = request.url.encodedPath
                val protectedDetail = path.startsWith("/api/v1/access-points/") &&
                    (path.endsWith("/nearest-stops") || path.endsWith("/load"))
                val authorizedRequest = if (protectedDetail) {
                    request.newBuilder().header("Authorization", "Bearer prism-example").build()
                } else request
                chain.proceed(authorizedRequest)
            }
        }
        return Retrofit.Builder()
            .baseUrl(baseUrl.trimEnd('/') + "/")
            .client(client.build())
            .addConverterFactory(json.asConverterFactory("application/json".toMediaType()))
            .build()
    }
}
