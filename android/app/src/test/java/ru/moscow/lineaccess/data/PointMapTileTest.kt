package ru.moscow.lineaccess.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PointMapTileTest {
    @Test
    fun projectsMoscowCoordinatesAndTileOrigin() {
        val moscow = requireNotNull(pointMapTile(55.731513, 37.603104))
        assertEquals(39613, moscow.x)
        assertEquals(20494, moscow.y)
        assertEquals(0.43618f, moscow.markerX, 0.0001f)
        assertEquals(0.57659f, moscow.markerY, 0.0001f)

        val center = requireNotNull(pointMapTile(0.0, 0.0))
        assertEquals(32768, center.x)
        assertEquals(32768, center.y)
        assertEquals(0f, center.markerX, 0.0001f)
        assertEquals(0f, center.markerY, 0.0001f)
    }

    @Test
    fun handlesWebMercatorBoundsAndRejectsUnsupportedCoordinates() {
        val northWest = requireNotNull(pointMapTile(85.05112878, -180.0))
        assertEquals(0, northWest.x)
        assertEquals(0, northWest.y)
        val southEast = requireNotNull(pointMapTile(-85.05112878, 180.0))
        assertEquals(65535, southEast.x)
        assertEquals(65535, southEast.y)
        assertNull(pointMapTile(85.052, 0.0))
        assertNull(pointMapTile(-85.052, 0.0))
        assertNull(pointMapTile(0.0, 180.001))
        assertNull(pointMapTile(Double.NaN, 0.0))
    }
}
