import { nextTick, onMounted, onUnmounted, ref, watch, type Ref } from "vue";

export interface SlidingIndicatorOptions {
  /** 用于查找当前激活子元素的 CSS 选择器 */
  activeSelector?: string;
  /** 仅返回底部下划线样式（高度固定、贴底），否则贴合激活元素完整宽高 */
  mode?: "pill" | "underline";
  /** underline 模式下的左右内缩（px） */
  insetX?: number;
}

/**
 * 轻量 GPU 合成滑块指示器（transform: translate3d + width/height）
 * 支持单行胶囊、多行换行胶囊与下划线导航条，自动响应容器缩放与字体布局变化。
 */
export function useSlidingIndicator(
  containerRef: Ref<HTMLElement | null>,
  options: SlidingIndicatorOptions = {}
) {
  const activeSelector =
    options.activeSelector || '[aria-pressed="true"], [aria-selected="true"], .is-active';
  const mode = options.mode || "pill";
  const insetX = options.insetX ?? 0;

  const visible = ref(false);
  const ready = ref(false);
  const style = ref<Record<string, string>>({
    transform: "translate3d(0px, 0px, 0px)",
    width: "0px",
    height: "0px",
    opacity: "0",
  });

  let ro: ResizeObserver | null = null;
  let rafId = 0;

  function measure() {
    const el = containerRef.value;
    if (!el) {
      visible.value = false;
      style.value = { ...style.value, opacity: "0" };
      return;
    }
    const active = el.querySelector<HTMLElement>(activeSelector);
    if (!active || active.offsetWidth === 0) {
      visible.value = false;
      ready.value = false;
      style.value = { ...style.value, opacity: "0" };
      return;
    }

    const x = active.offsetLeft + (mode === "underline" ? insetX : 0);
    const w = Math.max(0, active.offsetWidth - (mode === "underline" ? insetX * 2 : 0));

    if (mode === "underline") {
      style.value = {
        transform: `translate3d(${x}px, 0px, 0px)`,
        width: `${w}px`,
        opacity: "1",
      };
    } else {
      const y = active.offsetTop;
      const h = active.offsetHeight;
      style.value = {
        transform: `translate3d(${x}px, ${y}px, 0px)`,
        width: `${w}px`,
        height: `${h}px`,
        opacity: "1",
      };
    }

    const wasVisible = visible.value;
    visible.value = true;

    if (!ready.value || !wasVisible) {
      if (rafId) window.cancelAnimationFrame(rafId);
      rafId = window.requestAnimationFrame(() => {
        rafId = window.requestAnimationFrame(() => {
          ready.value = true;
        });
      });
    }
  }

  function update(instant = false) {
    if (instant) {
      ready.value = false;
    }
    nextTick(() => {
      measure();
    });
  }

  function bindObserver() {
    if (ro) {
      ro.disconnect();
      ro = null;
    }
    const el = containerRef.value;
    if (el && typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => {
        measure();
      });
      ro.observe(el);
    }
  }

  watch(
    containerRef,
    (nextEl, prevEl) => {
      if (nextEl !== prevEl) {
        bindObserver();
        if (nextEl) {
          update(true);
        } else {
          visible.value = false;
          ready.value = false;
        }
      }
    },
    { flush: "post" }
  );

  onMounted(() => {
    bindObserver();
    update(true);
  });

  onUnmounted(() => {
    if (ro) {
      ro.disconnect();
      ro = null;
    }
    if (rafId) {
      window.cancelAnimationFrame(rafId);
      rafId = 0;
    }
  });

  return {
    style,
    ready,
    visible,
    update,
    bindObserver,
  };
}
