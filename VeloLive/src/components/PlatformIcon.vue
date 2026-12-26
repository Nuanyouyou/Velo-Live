<script setup lang="ts">
import type { PlatformType } from "../types";

withDefaults(
  defineProps<{
    platform: PlatformType | string;
    size?: number;
  }>(),
  {
    size: 16,
  }
);
</script>

<template>
  <!-- 虎牙直播：官方经典亮橙圆角底 + 白色小虎头轮廓 + 橙色圆弧脸 + 白色播放三角 -->
  <svg
    v-if="platform === 'huya'"
    :width="size"
    :height="size"
    viewBox="0 0 64 64"
    fill="none"
    aria-hidden="true"
    class="shrink-0"
  >
    <rect x="2" y="2" width="60" height="60" rx="18" fill="#FF9800" />
    <!-- 白色小虎头（双耳 + 两侧腮须缺口 + 下方小领口） -->
    <path
      d="M20.5 18.2C23.5 18.7 26.8 19.6 29.8 19.6C32.5 19.6 35.1 18.5 38.2 17.8C41.8 20.6 46.2 25.1 48.2 31.4C49.2 34.4 49.4 37.3 49.0 39.2L44.2 38.2L47.8 43.2C47.0 44.8 45.6 46.1 44.3 46.8L40.3 43.6C40.7 45.5 41.3 48.1 41.6 49.6C38.4 51.3 34.7 52.1 30.8 52.1C27.2 52.1 24.0 51.4 21.4 50.0C21.8 47.9 22.3 45.5 22.8 43.4L18.6 46.8C17.1 45.7 15.8 44.2 15.2 42.5L19.4 38.0L14.4 38.8C14.1 35.6 15.1 31.3 17.0 27.1C18.2 24.4 19.5 21.1 20.5 18.2Z"
      fill="#FFFFFF"
    />
    <!-- 中间橙色圆弧脸屏 -->
    <path
      d="M21.0 34.0C21.0 27.2 25.4 22.8 32.0 22.8C38.6 22.8 43.0 27.2 43.0 34.0C43.0 38.2 40.3 40.4 35.2 40.8C33.1 41.0 30.9 41.0 28.8 40.8C23.7 40.4 21.0 38.2 21.0 34.0Z"
      fill="#FF9800"
    />
    <!-- 脸屏中央白色圆角播放三角形 -->
    <path
      d="M29.4 27.4C29.4 26.2 30.7 25.5 31.7 26.1L37.4 29.8C38.3 30.4 38.3 31.8 37.4 32.4L31.7 36.1C30.7 36.7 29.4 36.0 29.4 34.8V27.4Z"
      fill="#FFFFFF"
    />
  </svg>

  <!-- 斗鱼直播：官方经典橘红渐变圆角底 + 白灰大眼露齿小鲨鱼怀抱明黄鼠标 -->
  <svg
    v-else-if="platform === 'douyu'"
    :width="size"
    :height="size"
    viewBox="0 0 64 64"
    fill="none"
    aria-hidden="true"
    class="shrink-0"
  >
    <rect x="2" y="2" width="60" height="60" rx="18" fill="#FF6B1A" />
    <!-- 鲨鱼白色身体与背鳍、尾鳍 -->
    <path
      d="M11.5 29.5C14.8 20.8 23.6 13.8 36.8 14.0C42.2 14.1 46.8 15.2 51.8 16.5C50.4 20.6 47.2 24.4 44.2 26.6C46.5 32.4 46.4 39.2 43.6 44.5C40.4 50.4 33.8 53.8 26.4 53.5C28.1 50.6 28.2 47.4 26.8 45.2C20.2 44.8 14.5 39.8 11.5 29.5Z"
      fill="#F5F6F8"
      stroke="#2D1207"
      stroke-width="2.6"
      stroke-linejoin="round"
    />
    <!-- 张开的大笑嘴部与三颗白牙 -->
    <path
      d="M22.8 33.4C27.5 33.2 33.5 29.6 36.5 24.8C36.8 30.8 33.5 37.8 27.6 40.6C24.8 39.2 23.2 36.6 22.8 33.4Z"
      fill="#2D1207"
    />
    <path d="M25.4 33.0L27.5 37.4L29.6 31.8Z" fill="#FFFFFF" />
    <path d="M29.8 31.4L31.9 35.8L33.4 29.4Z" fill="#FFFFFF" />
    <path d="M33.6 28.8L35.0 32.6L36.0 26.5Z" fill="#FFFFFF" />
    <!-- 卡通大圆眼（黑瞳 + 白色反光月牙） -->
    <circle cx="26.5" cy="21.5" r="5.6" fill="#FFFFFF" stroke="#2D1207" stroke-width="2.4" />
    <circle cx="26.8" cy="21.5" r="3.4" fill="#2D1207" />
    <circle cx="28.6" cy="21.3" r="1.45" fill="#FFFFFF" />
    <!-- 怀抱的明黄色鼠标与鼠标线弧 -->
    <path
      d="M11.0 39.2C10.8 35.4 15.8 33.8 22.2 35.6"
      stroke="#2D1207"
      stroke-width="2.2"
      stroke-linecap="round"
    />
    <ellipse
      cx="22.8"
      cy="41.8"
      rx="9.4"
      ry="7.4"
      transform="rotate(24 22.8 41.8)"
      fill="#FFD014"
      stroke="#2D1207"
      stroke-width="2.5"
    />
    <path
      d="M19.8 36.2L22.6 41.2M18.0 42.5C21.2 39.8 25.0 38.6 29.2 39.2"
      stroke="#2D1207"
      stroke-width="2.0"
      stroke-linecap="round"
    />
    <!-- 抱住鼠标的白色小鳍 -->
    <path
      d="M36.8 37.8C33.2 40.6 28.4 42.0 24.4 42.2C27.5 44.6 31.8 45.2 35.4 43.2"
      fill="#F5F6F8"
      stroke="#2D1207"
      stroke-width="2.3"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>

  <!-- B站直播：官方粉红圆角底 + 纯白小电视 + 竖条粉眼（与安卓端 ic_platform_bilibili.xml 1:1 一致） -->
  <svg
    v-else
    :width="size"
    :height="size"
    viewBox="0 0 64 64"
    fill="none"
    aria-hidden="true"
    class="shrink-0"
  >
    <rect x="2" y="2" width="60" height="60" rx="18" fill="#FF6699" />
    <path
      d="M22.6 17.6L28.2 25.0M41.4 17.6L35.8 25.0"
      stroke="#FFFFFF"
      stroke-width="5.2"
      stroke-linecap="round"
    />
    <rect x="13.5" y="22.8" width="37" height="25.4" rx="7.2" fill="#FFFFFF" />
    <path
      d="M25.9 33.5V37.9M38.1 33.5V37.9"
      stroke="#D63F73"
      stroke-width="4.6"
      stroke-linecap="round"
    />
  </svg>
</template>
