import type { StreamLineGroup } from "../types";

/**
 * 根据当前选中的流代号（如 best / al_source / tx_4000k）定位对应的官方线路。
 */
export function resolveActiveLine(
  lines: StreamLineGroup[],
  selectedCode: string
): StreamLineGroup | null {
  if (!lines.length) return null;
  if (!selectedCode || selectedCode === "best") {
    return lines[0];
  }
  const matched = lines.find((l) =>
    l.qualities.some((q) => q.code === selectedCode)
  );
  return matched || lines[0];
}

/**
 * 切换线路时，真正切到目标线路的对应画质流：
 * - 若当前为 best（自动最优），切换到目标线路的最高原画流（如 tx_source / al_source），确保真实切换上游 CDN；
 * - 若当前为特定码率档位（如 4000k / 2000k / 500k），保持同档位切至目标线路。
 */
export function pickQualityForLine(
  targetLine: StreamLineGroup,
  currentCode: string,
  allLines: StreamLineGroup[]
): string {
  if (!targetLine.qualities.length) return currentCode || "best";
  const currentLine = resolveActiveLine(allLines, currentCode);
  const currentTier =
    currentLine?.qualities.find((q) => q.code === currentCode)?.tier || "source";

  if (currentTier === "best" || currentTier === "auto") {
    const srcOpt =
      targetLine.qualities.find((q) => q.tier === "auto" || q.tier === "source") ||
      targetLine.qualities.find((q) => q.code !== "best");
    return srcOpt ? srcOpt.code : targetLine.qualities[0].code;
  }

  const matched = targetLine.qualities.find((q) => q.tier === currentTier);
  if (matched) return matched.code;
  const fallbackNonBest = targetLine.qualities.find((q) => q.code !== "best");
  return fallbackNonBest ? fallbackNonBest.code : targetLine.qualities[0].code;
}
