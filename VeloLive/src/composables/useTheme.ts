import { computed, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { tauriBridge } from "../api/client";

export type ThemePreference = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

const STORAGE_KEY = "velo-color-scheme";

function readStoredPreference(): ThemePreference {
  try {
    const val = localStorage.getItem(STORAGE_KEY);
    if (val === "light" || val === "dark") return val;
  } catch {
    // ignore
  }
  return "system";
}

function getSystemScheme(): ResolvedTheme {
  if (typeof window === "undefined" || !window.matchMedia) return "dark";
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

const preference = ref<ThemePreference>(readStoredPreference());
const systemScheme = ref<ResolvedTheme>(getSystemScheme());
let initialized = false;

function syncMetaTag(pref: ThemePreference) {
  if (typeof document === "undefined") return;
  let meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (!meta) {
    meta = document.createElement("meta");
    meta.name = "color-scheme";
    document.head.appendChild(meta);
  }
  meta.content = pref === "system" ? "light dark" : pref;
}

function applyPreference(pref: ThemePreference, broadcast = true) {
  preference.value = pref;
  try {
    if (pref === "system") {
      localStorage.removeItem(STORAGE_KEY);
    } else {
      localStorage.setItem(STORAGE_KEY, pref);
    }
  } catch {
    // ignore storage blocked
  }
  syncMetaTag(pref);
  if (broadcast && tauriBridge.isTauri()) {
    tauriBridge.broadcastTheme(pref).catch(() => {});
  }
}

export function initThemeSync() {
  if (initialized) return;
  initialized = true;
  syncMetaTag(preference.value);

  if (typeof window !== "undefined" && window.matchMedia) {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onSystemChange = (e: MediaQueryListEvent) => {
      systemScheme.value = e.matches ? "dark" : "light";
    };
    mq.addEventListener("change", onSystemChange);
  }

  window.addEventListener("storage", (e) => {
    if (e.key === STORAGE_KEY) {
      const next = readStoredPreference();
      preference.value = next;
      syncMetaTag(next);
    }
  });

  if (tauriBridge.isTauri()) {
    listen<string>("velo://theme-changed", (ev) => {
      const next = ev.payload === "light" || ev.payload === "dark" ? ev.payload : "system";
      preference.value = next;
      syncMetaTag(next);
    }).catch(() => {});
  }
}

export function useTheme() {
  initThemeSync();

  const resolvedTheme = computed<ResolvedTheme>(() => {
    if (preference.value === "light" || preference.value === "dark") {
      return preference.value;
    }
    return systemScheme.value;
  });

  const isDark = computed(() => resolvedTheme.value === "dark");

  /** 顶栏二态快捷切换：切换到当前显示状态的反色；若恰好回到系统默认则清除覆写 */
  function toggleTheme() {
    const target: ResolvedTheme = resolvedTheme.value === "dark" ? "light" : "dark";
    if (target === systemScheme.value) {
      applyPreference("system", true);
    } else {
      applyPreference(target, true);
    }
  }

  /** 设置页三态显式切换：跟随系统 / 浅色 / 深色 */
  function setThemeMode(mode: ThemePreference) {
    applyPreference(mode, true);
  }

  return {
    preference,
    systemScheme,
    resolvedTheme,
    isDark,
    toggleTheme,
    setThemeMode,
  };
}
