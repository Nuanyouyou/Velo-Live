<script setup lang="ts">
import { ref, watch, nextTick } from "vue";
import { Trash2, Plus, X, RotateCcw, ArrowDown, Ban, SendHorizontal } from "lucide-vue-next";
import { useAppStore } from "../stores/app";
import { useTheme } from "../composables/useTheme";
import { api } from "../api/client";
import { ASPECT_OPTIONS, type AspectMode, type DrawerTab, type EngineType } from "../types";

const store = useAppStore();
const { isDark } = useTheme();
const chatBoxRef = ref<HTMLElement | null>(null);
const autoScroll = ref(true);
const newKeyword = ref("");
const chatDraft = ref("");
const sendingChat = ref(false);

async function sendLocalChat() {
  const text = chatDraft.value.trim();
  if (!text || sendingChat.value) return;
  sendingChat.value = true;
  chatDraft.value = "";
  autoScroll.value = true;
  try {
    await api.sendLocalDanmaku(text);
  } catch {
    // 若后端未连接，降级仅写入本地聊天列表
    store.chatMessages.push({
      id: Date.now(),
      user: "我",
      text,
      color: "#C4622D",
      ts: Date.now(),
    });
  } finally {
    sendingChat.value = false;
    await nextTick();
    if (chatBoxRef.value) {
      chatBoxRef.value.scrollTop = chatBoxRef.value.scrollHeight;
    }
  }
}

const tabs: Array<{ id: DrawerTab; label: string }> = [
  { id: "chat", label: "聊天" },
  { id: "danmaku", label: "弹幕" },
  { id: "quality", label: "画面" },
];

watch(
  () => store.chatMessages.length,
  async () => {
    if (!autoScroll.value || store.drawerTab !== "chat") return;
    await nextTick();
    if (chatBoxRef.value) {
      chatBoxRef.value.scrollTop = chatBoxRef.value.scrollHeight;
    }
  }
);

function onChatScroll() {
  const el = chatBoxRef.value;
  if (!el) return;
  autoScroll.value = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
}

function scrollToBottom() {
  autoScroll.value = true;
  if (chatBoxRef.value) {
    chatBoxRef.value.scrollTop = chatBoxRef.value.scrollHeight;
  }
}

function resolveChatColor(hex?: string): string {
  if (!hex || hex.toUpperCase() === "#FFFFFF") {
    return "var(--text-primary)";
  }
  // 浅色模式下避免高亮度纯黄/浅青色在白底看不清，统一回退到清晰对比色
  if (!isDark.value && ["#FFFF00", "#00FFFF", "#FFE4C4"].includes(hex.toUpperCase())) {
    return "var(--accent)";
  }
  return hex;
}

function applyDanmakuPreset(preset: "huya" | "minimal" | "clear") {
  if (preset === "huya") {
    store.updateDanmakuLive(
      { enabled: true, font_size: 34, opacity: 0.47, area_ratio: 0.27, duration: 11.2, max_active: 24, bold: true, outline: 1.0 },
      true
    );
  } else if (preset === "minimal") {
    store.updateDanmakuLive(
      { enabled: true, font_size: 30, opacity: 0.36, area_ratio: 0.18, duration: 11.8, max_active: 14, bold: true, outline: 0.8 },
      true
    );
  } else {
    store.updateDanmakuLive(
      { enabled: true, font_size: 38, opacity: 0.78, area_ratio: 0.42, duration: 10.2, max_active: 32, bold: true, outline: 1.2 },
      true
    );
  }
}

function addBlockKeyword(word?: string) {
  const kw = (word ?? newKeyword.value).trim();
  if (!kw) return;
  const list = [...store.config.danmaku.block_keywords];
  if (!list.includes(kw)) {
    list.push(kw);
    store.updateDanmakuLive({ block_keywords: list }, true);
    store.showToast(`已屏蔽：${kw}`);
  }
  if (word === undefined) newKeyword.value = "";
}

function removeBlockKeyword(kw: string) {
  const list = store.config.danmaku.block_keywords.filter((item) => item !== kw);
  store.updateDanmakuLive({ block_keywords: list }, true);
}

async function clearScreenDanmaku() {
  await api.clearDanmaku();
}

function selectEngineCard(id: EngineType) {
  store.switchEngine({ ...store.config.engine, engine: id });
}

function toggleEngineFlag(key: "hud_lock" | "pre_clean_crosshair" | "odd_sharpness" | "vsr_stack") {
  store.switchEngine({ ...store.config.engine, [key]: !store.config.engine[key] });
}

function resetVisualDefaults() {
  store.updateVisualLive(
    { rcas_sharpness: 0.85, qcom_strength: 5.0, saturation: 5, contrast: 2, brightness: 0, aspect_mode: "auto" },
    true
  );
  store.showToast("已恢复默认画面参数");
}

function selectAspect(mode: AspectMode) {
  store.updateVisualLive({ aspect_mode: mode }, true);
}
</script>

<template>
  <aside
    v-show="!store.isFullscreen && !store.isMiniMode && !store.isWindowFullscreen && store.drawerOpen"
    class="theme-surface w-[304px] shrink-0 bg-[var(--bg-surface)] border-l border-[var(--border-subtle)] flex flex-col overflow-hidden"
  >
    <!-- 方案 B 温润编辑风无框底线分段栏 -->
    <div class="h-[54px] shrink-0 border-b border-[var(--border-subtle)] px-4 flex items-end gap-5">
      <button
        v-for="tab in tabs"
        :key="tab.id"
        type="button"
        class="relative pb-3 text-[13px] transition-colors cursor-pointer"
        :class="
          store.drawerTab === tab.id
            ? 'font-semibold text-[var(--text-primary)]'
            : 'font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)]'
        "
        @click="store.drawerTab = tab.id"
      >
        <span>{{ tab.label }}</span>
        <span
          v-if="store.drawerTab === tab.id"
          aria-hidden="true"
          class="absolute inset-x-0 bottom-0 h-[2px] rounded-full bg-[var(--accent)]"
        />
      </button>
    </div>

    <Transition name="subpanel" mode="out-in">
      <!-- 聊天（方案 B 温润阅读节奏：色点 + 柔灰昵称 + 清晰正文） -->
      <div v-if="store.drawerTab === 'chat'" key="chat" class="relative flex-1 flex flex-col overflow-hidden">
        <div
          ref="chatBoxRef"
          class="flex-1 overflow-y-auto px-4 py-3 divide-y divide-[var(--border-subtle)] text-[12.5px] select-text"
          style="contain: layout style;"
          @scroll="onChatScroll"
        >
          <div
            v-if="!store.chatMessages.length"
            class="h-full flex items-center justify-center text-[var(--text-muted)] text-xs"
          >
            等待弹幕进入...
          </div>

          <div
            v-for="msg in store.chatMessages"
            :key="msg.id"
            class="group py-2 hover:bg-[var(--bg-hover)]/60 -mx-2 px-2 rounded-lg leading-relaxed flex items-start justify-between gap-2 transition-colors"
          >
            <div class="min-w-0 break-all">
              <div class="flex items-center gap-1.5 text-[11px] text-[var(--text-muted)] mb-0.5">
                <span
                  v-if="msg.color && msg.color.toUpperCase() !== '#FFFFFF'"
                  class="w-1.5 h-1.5 rounded-full shrink-0"
                  :style="{ backgroundColor: resolveChatColor(msg.color) }"
                />
                <span class="font-medium truncate">{{ msg.user }}</span>
              </div>
              <div class="text-[12.5px] text-[var(--text-primary)] leading-[1.45]">
                {{ msg.text }}
              </div>
            </div>
            <button
              type="button"
              title="屏蔽此关键词"
              class="opacity-0 group-hover:opacity-100 shrink-0 text-[var(--text-muted)] hover:text-[var(--heart)] p-1 cursor-pointer transition-opacity"
              @click="addBlockKeyword(msg.text.slice(0, 12))"
            >
              <Ban class="w-3 h-3" />
            </button>
          </div>
        </div>

        <button
          v-if="!autoScroll && store.chatMessages.length > 0"
          type="button"
          class="absolute bottom-[74px] left-1/2 -translate-x-1/2 px-3 py-1 rounded-full bg-[var(--accent)] text-[var(--accent-fg)] font-medium text-[11px] shadow-lg flex items-center gap-1 cursor-pointer"
          @click="scrollToBottom"
        >
          <ArrowDown class="w-3 h-3" />
          最新消息
        </button>

        <!-- 底部本地弹幕发送栏：高度与边距严格对齐左侧 PlayerControls (pt-2 pb-2.5 + h-[48px]) -->
        <div class="shrink-0 px-3 pt-2 pb-2.5 bg-[var(--bg-surface)] select-none">
          <div
            class="h-[48px] rounded-[14px] bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] focus-within:border-[var(--accent-border)] pl-3.5 pr-2 flex items-center gap-2 transition-colors"
          >
            <input
              v-model="chatDraft"
              type="text"
              maxlength="80"
              placeholder="发条弹幕聊聊…"
              aria-label="发送弹幕"
              class="flex-1 min-w-0 bg-transparent text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
              @keydown.enter.prevent="sendLocalChat"
            />
            <button
              type="button"
              :disabled="!chatDraft.trim() || sendingChat"
              title="发送弹幕（本地上屏显示）"
              aria-label="发送弹幕"
              class="velo-press w-8 h-8 rounded-full bg-[var(--accent)] hover:opacity-90 disabled:opacity-35 text-[var(--accent-fg)] flex items-center justify-center shrink-0 transition-opacity cursor-pointer"
              @click="sendLocalChat"
            >
              <SendHorizontal class="w-3.5 h-3.5" />
            </button>
          </div>
        </div>
      </div>

      <!-- 弹幕样式 -->
      <div v-else-if="store.drawerTab === 'danmaku'" key="danmaku" class="flex-1 overflow-y-auto p-3.5 space-y-4 text-xs">
        <div class="flex items-center justify-between pb-3 border-b border-[var(--border-subtle)]">
          <span class="text-[var(--text-primary)] font-medium">显示滚动弹幕</span>
          <div class="flex items-center gap-2">
            <button
              type="button"
              title="清屏"
              class="p-1 rounded-md hover:bg-[var(--bg-hover)] text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
              @click="clearScreenDanmaku"
            >
              <Trash2 class="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              role="switch"
              :aria-checked="store.config.danmaku.enabled"
              aria-label="显示滚动弹幕"
              class="velo-switch"
              @click="store.updateDanmakuLive({ enabled: !store.config.danmaku.enabled }, true)"
            />
          </div>
        </div>

        <div class="grid grid-cols-3 gap-1.5">
          <button
            type="button"
            class="py-1.5 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-[var(--text-primary)] text-[11px] font-medium cursor-pointer transition-colors"
            @click="applyDanmakuPreset('huya')"
          >
            虎牙默认
          </button>
          <button
            type="button"
            class="py-1.5 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] text-[11px] font-medium cursor-pointer transition-colors"
            @click="applyDanmakuPreset('minimal')"
          >
            极简顶部
          </button>
          <button
            type="button"
            class="py-1.5 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] text-[11px] font-medium cursor-pointer transition-colors"
            @click="applyDanmakuPreset('clear')"
          >
            大字清晰
          </button>
        </div>

        <div class="space-y-3.5">
          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>字号</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ store.config.danmaku.font_size }} px</span>
            </div>
            <input
              type="range"
              min="20"
              max="56"
              step="1"
              :value="store.config.danmaku.font_size"
              class="w-full"
              @input="store.updateDanmakuLive({ font_size: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>

          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>不透明度</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ Math.round(store.config.danmaku.opacity * 100) }}%</span>
            </div>
            <input
              type="range"
              min="15"
              max="100"
              step="1"
              :value="Math.round(store.config.danmaku.opacity * 100)"
              class="w-full"
              @input="store.updateDanmakuLive({ opacity: Number(($event.target as HTMLInputElement).value) / 100 })"
            />
          </div>

          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>屏幕占比</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ Math.round(store.config.danmaku.area_ratio * 100) }}%</span>
            </div>
            <input
              type="range"
              min="15"
              max="85"
              step="1"
              :value="Math.round(store.config.danmaku.area_ratio * 100)"
              class="w-full"
              @input="store.updateDanmakuLive({ area_ratio: Number(($event.target as HTMLInputElement).value) / 100 })"
            />
          </div>

          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>过屏耗时</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ store.config.danmaku.duration.toFixed(1) }} s</span>
            </div>
            <input
              type="range"
              min="6"
              max="18"
              step="0.2"
              :value="store.config.danmaku.duration"
              class="w-full"
              @input="store.updateDanmakuLive({ duration: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>

          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>同屏上限</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ store.config.danmaku.max_active }} 条</span>
            </div>
            <input
              type="range"
              min="8"
              max="50"
              step="2"
              :value="store.config.danmaku.max_active"
              class="w-full"
              @input="store.updateDanmakuLive({ max_active: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>

          <div class="flex items-center justify-between pt-2 border-t border-[var(--border-subtle)]">
            <div class="flex items-center gap-2 text-[var(--text-primary)]">
              <span>粗体</span>
              <button
                type="button"
                role="switch"
                :aria-checked="store.config.danmaku.bold"
                aria-label="弹幕粗体"
                class="velo-switch"
                @click="store.updateDanmakuLive({ bold: !store.config.danmaku.bold }, true)"
              />
            </div>
            <div class="flex items-center gap-2">
              <span class="text-[var(--text-secondary)]">描边</span>
              <input
                type="range"
                min="0"
                max="2.5"
                step="0.1"
                :value="store.config.danmaku.outline"
                class="w-20"
                @input="store.updateDanmakuLive({ outline: Number(($event.target as HTMLInputElement).value) })"
              />
            </div>
          </div>
        </div>

        <div class="pt-3 border-t border-[var(--border-subtle)]">
          <div class="text-[var(--text-secondary)] mb-2">屏蔽关键词</div>
          <form class="flex gap-1.5 mb-2" @submit.prevent="addBlockKeyword()">
            <input
              v-model="newKeyword"
              type="text"
              placeholder="输入屏蔽词..."
              class="flex-1 h-7 px-2.5 rounded-lg bg-[var(--bg-input)] border border-[var(--border-subtle)] text-xs text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none focus:border-[var(--accent)]"
            />
            <button
              type="submit"
              class="px-2 rounded-lg bg-[var(--bg-surface-alt)] hover:bg-[var(--bg-active)] text-[var(--text-primary)] cursor-pointer transition-colors"
            >
              <Plus class="w-3.5 h-3.5" />
            </button>
          </form>
          <div class="flex flex-wrap gap-1.5">
            <span
              v-for="kw in store.config.danmaku.block_keywords"
              :key="kw"
              class="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-[var(--bg-surface-alt)] text-[var(--text-secondary)] text-[11px]"
            >
              {{ kw }}
              <button
                type="button"
                class="text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
                @click="removeBlockKeyword(kw)"
              >
                <X class="w-3 h-3" />
              </button>
            </span>
          </div>
        </div>
      </div>

      <!-- 画面与补帧 -->
      <div v-else key="quality" class="flex-1 overflow-y-auto p-3.5 space-y-4 text-xs">
        <div class="space-y-1.5">
          <div class="text-[var(--text-secondary)] mb-1">补帧 / 超分模式</div>
          <button
            v-for="opt in store.adaptiveEngineOptions"
            :key="opt.id"
            type="button"
            :disabled="!opt.available"
            class="w-full text-left px-3 py-2 rounded-xl border transition-all"
            :class="
              !opt.available
                ? 'bg-[var(--bg-surface)]/45 border-[var(--border-subtle)] text-[var(--text-muted)] opacity-55 cursor-not-allowed'
                : store.config.engine.engine === opt.id
                  ? 'bg-[var(--accent-soft)] border-[var(--accent)] text-[var(--text-primary)] cursor-pointer'
                  : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer'
            "
            @click="opt.available && selectEngineCard(opt.id)"
          >
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-1.5 min-w-0">
                <span class="font-medium text-[var(--text-primary)] truncate">{{ opt.name }}</span>
                <span
                  v-if="opt.recommended"
                  class="px-1.5 py-[1px] rounded bg-[var(--accent)] text-white text-[9.5px] font-medium shrink-0"
                >
                  推荐
                </span>
              </div>
              <span class="text-[10px] font-mono-tech text-[var(--text-muted)] shrink-0">
                {{ opt.backend_label || opt.short }}
              </span>
            </div>
            <div class="text-[10.5px] font-medium text-[var(--accent-text)] mt-0.5">
              {{ opt.bestFor }}
            </div>
            <p class="text-[11px] text-[var(--text-muted)] mt-0.5 leading-snug">
              {{ !opt.available && opt.reason ? opt.reason : opt.desc }}
            </p>
          </button>
        </div>

        <div
          v-if="['drba', 'drba_lite', 'rife', 'mvt', 'svp'].includes(store.config.engine.engine)"
          class="pt-3 border-t border-[var(--border-subtle)] space-y-2.5"
        >
          <div class="flex items-center justify-between text-[var(--text-primary)]">
            <span>静态准星 / HUD 防抖锁</span>
            <button
              type="button"
              role="switch"
              :aria-checked="store.config.engine.hud_lock"
              aria-label="静态准星防抖锁"
              class="velo-switch"
              @click="toggleEngineFlag('hud_lock')"
            />
          </div>
          <div class="flex items-center justify-between text-[var(--text-primary)]">
            <span>奇数插值帧清晰度补偿</span>
            <button
              type="button"
              role="switch"
              :aria-checked="store.config.engine.odd_sharpness"
              aria-label="奇数插值帧清晰度补偿"
              class="velo-switch"
              @click="toggleEngineFlag('odd_sharpness')"
            />
          </div>
          <div
            v-if="store.supportsRtxVsr || store.config.engine.vsr_stack"
            class="pt-2 border-t border-[var(--border-subtle)] space-y-1"
          >
            <div class="flex items-center justify-between text-[var(--text-primary)]">
              <div class="flex items-center gap-1.5 min-w-0">
                <span>叠加 RTX VSR 超分</span>
                <span class="px-1.5 py-[1px] rounded bg-emerald-500/15 text-emerald-500 text-[9.5px] font-medium shrink-0">
                  RTX
                </span>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="Boolean(store.config.engine.vsr_stack)"
                aria-label="叠加 RTX VSR 超分"
                class="velo-switch"
                @click="toggleEngineFlag('vsr_stack')"
              />
            </div>
            <p class="text-[10.5px] text-[var(--text-muted)] leading-snug">
              适合 720p/低码率源；推荐搭配 MVT 120 或 DRBA 轻量（需在 NVIDIA App 开启超分辨率）。
            </p>
          </div>
        </div>

        <div class="pt-3 border-t border-[var(--border-subtle)] space-y-2">
          <div class="text-[var(--text-secondary)]">画面比例与填充</div>
          <div class="grid grid-cols-3 gap-1.5">
            <button
              v-for="opt in ASPECT_OPTIONS"
              :key="opt.id"
              type="button"
              :title="opt.desc"
              class="py-1.5 px-2 rounded-lg text-[11px] font-medium border transition-colors cursor-pointer"
              :class="
                (store.config.visual.aspect_mode || 'auto') === opt.id
                  ? 'bg-[var(--accent-soft)] border-[var(--accent)] text-[var(--accent)]'
                  : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)]'
              "
              @click="selectAspect(opt.id)"
            >
              {{ opt.short }}
            </button>
          </div>
        </div>

        <div class="pt-3 border-t border-[var(--border-subtle)] space-y-3">
          <div class="flex items-center justify-between">
            <span class="text-[var(--text-secondary)]">实时画质微调</span>
            <button
              type="button"
              class="text-[11px] text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center gap-1 cursor-pointer transition-colors"
              @click="resetVisualDefaults"
            >
              <RotateCcw class="w-3 h-3" />
              重置
            </button>
          </div>

          <div v-if="store.config.engine.engine !== 'vsr' && !(store.config.engine.vsr_stack && store.supportsRtxVsr)">
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>RCAS 锐化</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ store.config.visual.rcas_sharpness.toFixed(2) }}</span>
            </div>
            <input
              type="range"
              min="0"
              max="1"
              step="0.05"
              :value="store.config.visual.rcas_sharpness"
              class="w-full"
              @input="store.updateVisualLive({ rcas_sharpness: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>
          <div
            v-else-if="store.config.engine.engine !== 'vsr'"
            class="text-[11px] text-[var(--text-muted)] leading-snug"
          >
            已叠加 RTX VSR 超分，自动停用 RCAS 锐化以避免双重锐化白边。
          </div>

          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>饱和度</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ store.config.visual.saturation }}</span>
            </div>
            <input
              type="range"
              min="-20"
              max="25"
              step="1"
              :value="store.config.visual.saturation"
              class="w-full"
              @input="store.updateVisualLive({ saturation: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>

          <div>
            <div class="flex justify-between mb-1 text-[var(--text-secondary)]">
              <span>对比度</span>
              <span class="font-mono-tech text-[var(--text-primary)]">{{ store.config.visual.contrast }}</span>
            </div>
            <input
              type="range"
              min="-20"
              max="20"
              step="1"
              :value="store.config.visual.contrast"
              class="w-full"
              @input="store.updateVisualLive({ contrast: Number(($event.target as HTMLInputElement).value) })"
            />
          </div>
        </div>
      </div>
    </Transition>
  </aside>
</template>

<style scoped>
.drawer-pill {
  transition: transform 0.24s cubic-bezier(0.22, 1, 0.36, 1);
}
@media (prefers-reduced-motion: reduce) {
  .drawer-pill {
    transition-duration: 0.06s;
  }
}
</style>
