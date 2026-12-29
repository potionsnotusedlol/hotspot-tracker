package ru.moscow.hotspot_tracker.catalog.dto;

/**
 * Page mode ({@code page}) or keyset mode ({@code cursor}, FR-CAT-03). Both at once are an error, neither means
 * the first page.
 *
 * @param page 0-based page number or {@code null}
 * @param size page size, 1 to 100
 * @param cursor {@code nextCursor} of the previous page or {@code null}, USER and above
 */
public record CatalogPageRequest(Integer page, int size, String cursor) {

    /** Page size when the caller does not choose one. */
    public static final int DEFAULT_SIZE = 20;

    /** The first page of the default size. */
    public static CatalogPageRequest first() {
        return new CatalogPageRequest(null, DEFAULT_SIZE, null);
    }
}
