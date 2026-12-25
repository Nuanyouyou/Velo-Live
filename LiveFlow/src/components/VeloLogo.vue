<script setup lang="ts">
import logoUrl from "../assets/velo-logo.png";

withDefaults(
  defineProps<{
    size?: number;
  }>(),
  { size: 23 }
);
</script>

<template>
  <img
    :src="logoUrl"
    :width="size"
    :height="size"
    alt="流帧直播 Velo Live"
    draggable="false"
    class="shrink-0 object-contain select-none"
    :style="{ width: `${size}px`, height: `${size}px` }"
  />
</template>
