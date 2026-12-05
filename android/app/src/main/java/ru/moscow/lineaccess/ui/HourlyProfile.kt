package ru.moscow.lineaccess.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import java.text.NumberFormat
import java.util.Locale
import kotlin.math.max
import ru.moscow.lineaccess.R
import ru.moscow.lineaccess.data.DetailResult
import ru.moscow.lineaccess.data.HourEstimate
import ru.moscow.lineaccess.data.LoadProfile

@Composable
internal fun HourlyProfile(label: Int, result: DetailResult<LoadProfile>?) {
    val title = stringResource(label)
    val type = MaterialTheme.typography
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(title, Modifier.semantics { heading() }, style = type.titleMedium)
        when (result) {
            null -> SectionLoading(R.string.point_profile_loading)
            is DetailResult.Error -> SectionError(result)
            is DetailResult.Data -> {
                val hours = result.value.hours.sortedBy { it.hour }
                val peak = hours.maxByOrNull { it.load ?: -1.0 }
                val peakLoad = peak?.load
                if (peakLoad == null) {
                    Text(stringResource(R.string.point_profile_empty), style = type.bodyMedium)
                } else {
                    val peakText = stringResource(
                        R.string.point_peak, hourLabel(peak.hour), formatEstimate(peakLoad)
                    )
                    LoadChart(hours, stringResource(R.string.point_chart_description, title), peakLoad)
                    Text(peakText, style = type.bodyMedium)
                    var showValues by rememberSaveable { mutableStateOf(false) }
                    TextButton(onClick = { showValues = !showValues }, modifier = Modifier.heightIn(min = 48.dp)) {
                        Text(stringResource(if (showValues) R.string.point_hide_hours else R.string.point_show_hours))
                    }
                    if (showValues) hours.forEach { estimate ->
                        val value = estimate.load?.let { stringResource(R.string.point_people, formatEstimate(it)) }
                            ?: stringResource(R.string.point_hour_missing)
                        Text(stringResource(R.string.point_hour_value, hourLabel(estimate.hour), value),
                            style = type.bodyMedium)
                    }
                }
            }
        }
    }
}

@Composable
private fun LoadChart(hours: List<HourEstimate>, description: String, peak: Double) {
    val colors = MaterialTheme.colorScheme
    val labelStyle = MaterialTheme.typography.labelMedium
    Canvas(Modifier.fillMaxWidth().height(132.dp).semantics { contentDescription = description }) {
        val inset = 4.dp.toPx()
        val width = (size.width - 2 * inset).coerceAtLeast(0f)
        val height = size.height - 2 * inset
        val path = Path()
        var contiguous = false
        for (index in 0..4) {
            val y = inset + height * index / 4
            drawLine(colors.outlineVariant, Offset(inset, y), Offset(inset + width, y), 1.dp.toPx())
        }
        hours.forEach { hour ->
            val load = hour.load
            if (load == null) {
                contiguous = false
            } else {
                val x = inset + width * hour.hour / 23
                val y = inset + height * (1 - load / max(peak, 1.0)).toFloat()
                if (contiguous) path.lineTo(x, y) else path.moveTo(x, y)
                drawCircle(colors.primary, 2.dp.toPx(), Offset(x, y))
                contiguous = true
            }
        }
        drawPath(path, colors.primary, style = Stroke(2.dp.toPx()))
    }
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        listOf(0, 12, 23).forEach { Text(hourLabel(it), style = labelStyle, color = colors.onSurfaceVariant) }
    }
}

internal fun formatEstimate(value: Double): String = NumberFormat.getNumberInstance()
    .apply { maximumFractionDigits = 2 }.format(value)

private fun hourLabel(hour: Int): String = String.format(Locale.ROOT, "%02d:00", hour)
