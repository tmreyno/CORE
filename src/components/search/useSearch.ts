// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * Reactive search hook — debounced query, search history,
 * project saves and optional legacy per-project history.
 */

import { createSignal, createEffect, onCleanup, onMount } from "solid-js";
import type { SearchFilter, SearchResult, SavedSearch, UseSearchOptions } from "./types";
import { logger } from "../../utils/logger";
import { readSavedSearches } from "../../hooks/project/reviewWorkspace";
import { generateId } from "../../types/project";

const log = logger.scope("useSearch");

export function useSearch(options: UseSearchOptions = {}) {
  const debounceMs = options.debounceMs ?? 300;
  const maxHistory = options.maxHistory ?? 20;
  const storageKey = options.storageKey;

  const [query, setQuery] = createSignal("");
  const [debouncedQuery, setDebouncedQuery] = createSignal("");
  const [filters, setFilters] = createSignal<SearchFilter>({});
  const [results, setResults] = createSignal<SearchResult[]>([]);
  const [isSearching, setIsSearching] = createSignal(false);
  const [searchHistory, setSearchHistory] = createSignal<string[]>([]);
  const [savedSearches, setSavedSearches] = createSignal<SavedSearch[]>(options.saved ?? []);

  // Debounce query
  createEffect(() => {
    const q = query();
    const debounceTimer = window.setTimeout(() => {
      setDebouncedQuery(q);
    }, debounceMs);
    onCleanup(() => clearTimeout(debounceTimer));
  });

  // Load history from localStorage
  onMount(() => {
    const key = storageKey ?? options.legacySavedKey;
    if (!key) return;
    try {
      const stored = localStorage.getItem(key);
      if (stored) {
        const data = JSON.parse(stored);
        if (storageKey && Array.isArray(data.history)) setSearchHistory(data.history.filter((q: unknown) => typeof q === "string"));
        // Migrate earlier per-project browser saves only if the project has
        // never captured a search list. An empty project list is intentional.
        if (options.saved === undefined) setSavedSearches(readSavedSearches(data.saved));
      }
    } catch (e) {
      log.warn("Failed to load search history:", e);
    }
  });

  // Save history to localStorage
  const saveToStorage = () => {
    if (!storageKey) return;
    try {
      localStorage.setItem(storageKey, JSON.stringify({
        history: searchHistory(),
        saved: savedSearches(),
      }));
    } catch (e) {
      log.warn("Failed to save search history:", e);
    }
  };

  // Add to history
  const addToHistory = (q: string) => {
    if (!q.trim()) return;
    setSearchHistory((prev) => {
      const filtered = prev.filter((h) => h !== q);
      const updated = [q, ...filtered].slice(0, maxHistory);
      return updated;
    });
    saveToStorage();
  };

  // Clear history
  const clearHistory = () => {
    setSearchHistory([]);
    saveToStorage();
  };

  // Save current search
  const saveSearch = (name: string) => {
    const newSaved: SavedSearch = {
      id: generateId(),
      name,
      query: query(),
      filters: structuredClone(filters()),
      createdAt: new Date(),
    };
    setSavedSearches((prev) => [...prev, newSaved]);
    options.onSavedChange?.();
    saveToStorage();
  };

  // Delete saved search
  const deleteSavedSearch = (id: string) => {
    setSavedSearches((prev) => prev.filter((s) => s.id !== id));
    options.onSavedChange?.();
    saveToStorage();
  };

  // Load a saved search
  const loadSavedSearch = (saved: SavedSearch) => {
    setQuery(saved.query);
    setFilters(structuredClone(saved.filters));
  };

  // Update filter
  const updateFilter = <K extends keyof SearchFilter>(key: K, value: SearchFilter[K]) => {
    setFilters((prev) => ({ ...prev, [key]: value }));
  };

  // Reset filters
  const resetFilters = () => {
    setFilters({});
  };

  // Clear search
  const clearSearch = () => {
    setQuery("");
    setResults([]);
  };

  return {
    query,
    setQuery,
    debouncedQuery,
    filters,
    setFilters,
    updateFilter,
    resetFilters,
    results,
    setResults,
    isSearching,
    setIsSearching,
    searchHistory,
    addToHistory,
    clearHistory,
    savedSearches,
    saveSearch,
    deleteSavedSearch,
    loadSavedSearch,
    clearSearch,
  };
}
