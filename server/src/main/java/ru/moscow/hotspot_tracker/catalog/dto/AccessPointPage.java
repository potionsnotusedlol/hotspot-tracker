package ru.moscow.hotspot_tracker.catalog.dto;

import java.util.List;

/**
 * One page of the catalog. In keyset mode {@code page}, {@code totalElements} and {@code totalPages} are
 * {@code null}. {@code nextCursor} is {@code null} on the last page and for a guest.
 */
public record AccessPointPage(
        List<AccessPointSummary> content,
        Integer page,
        int size,
        Long totalElements,
        Integer totalPages,
        String nextCursor) {}
