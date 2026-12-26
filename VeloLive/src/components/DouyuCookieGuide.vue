<script setup lang="ts">
import { ref } from "vue";
import { Check, Copy } from "lucide-vue-next";

withDefaults(
  defineProps<{
    compact?: boolean;
  }>(),
  {
    compact: false,
  }
);

const copied = ref(false);
let copyTimer: number | null = null;

async function copyDouyuUrl() {
  const url = "https://www.douyu.com";
  try {
    await navigator.clipboard.writeText(url);
  } catch {
    const ta = document.createElement("textarea");
    ta.value = url;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    document.execCommand("copy");
    document.body.removeChild(ta);
  }
  copied.value = true;
  if (copyTimer !== null) window.clearTimeout(copyTimer);
  copyTimer = window.setTimeout(() => {
    copied.value = false;
  }, 1800);
}
</script>

<template>
  <div
    class="select-text rounded-xl bg-[var(--bg-surface-alt)] border border-[var(--border-subtle)] text-[11.5px] leading-relaxed text-[var(--text-secondary)]"
    :class="compact ? 'p-3 space-y-2' : 'p-3.5 space-y-2.5'"
  >
    <div class="font-medium text-[var(--text-primary)] flex items-center justify-between gap-2 select-none">
      <span>如何获取并填入斗鱼 Cookie（约 20 秒）</span>
      <span class="text-[10.5px] font-normal text-[var(--text-muted)]">仅本地保存 · 不上传</span>
    </div>

    <ol class="space-y-1.5 pl-4 list-decimal marker:text-[var(--accent)] marker:font-semibold">
      <li>
        用 Edge 或 Chrome 浏览器打开
        <span class="inline-flex items-center gap-1 align-middle mx-0.5">
          <code
            class="select-all px-1.5 py-0.5 rounded bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-mono-tech text-[10.5px] text-[var(--text-primary)] cursor-text"
          >
            www.douyu.com
          </code>
          <button
            type="button"
            :title="copied ? '已复制网址' : '一键复制 https://www.douyu.com'"
            class="select-none inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded bg-[var(--bg-surface)] hover:bg-[var(--accent-soft)] border border-[var(--border-subtle)] hover:border-[var(--accent)] text-[10px] font-medium transition-colors cursor-pointer"
            :class="copied ? 'text-emerald-500 border-emerald-500/40' : 'text-[var(--text-secondary)] hover:text-[var(--accent)]'"
            @click="copyDouyuUrl"
          >
            <Check v-if="copied" class="w-2.5 h-2.5" />
            <Copy v-else class="w-2.5 h-2.5" />
            <span>{{ copied ? "已复制" : "复制" }}</span>
          </button>
        </span>
        并<strong>登录斗鱼账号</strong>，随意点开一个正在直播的房间。
      </li>
      <li>
        按键盘
        <kbd class="px-1.5 py-0.5 rounded bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-mono-tech text-[10.5px] text-[var(--text-primary)]">F12</kbd>
        打开开发者工具，切换到顶部 <strong>网络（Network）</strong> 标签页，再按
        <kbd class="px-1.5 py-0.5 rounded bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-mono-tech text-[10.5px] text-[var(--text-primary)]">F5</kbd>
        刷新页面。
      </li>
      <li>
        在左侧请求列表顶部点击第一个主页面请求（或任意 <code class="select-all font-mono-tech text-[10.5px]">douyu.com</code> 请求），右侧切到 <strong>标头（Headers）</strong> → 向下找到 <strong>请求标头（Request Headers）</strong> 里的
        <code class="select-all px-1 py-0.5 rounded bg-[var(--bg-surface)] border border-[var(--border-subtle)] font-mono-tech text-[10.5px] text-[var(--text-primary)]">cookie</code>
        字段。
      </li>
      <li>
        右键复制该 <code class="select-all font-mono-tech text-[10.5px]">cookie</code> 的完整值（需包含 <code class="select-all font-mono-tech text-[10.5px]">dy_did</code> 与 <code class="select-all font-mono-tech text-[10.5px]">acf_auth</code> 等字段），粘贴到上方输入框并保存即可解锁 8M~15M 原画 1080P60。
      </li>
    </ol>
  </div>
</template>
