enum VideoRenderMode {
  placeholder,
  native,
  fallback,
}

VideoRenderMode chooseVideoRenderMode({
  required bool hasRenderer,
  required bool hasFallbackFrame,
}) {
  if (hasFallbackFrame) return VideoRenderMode.fallback;
  if (hasRenderer) return VideoRenderMode.native;
  return VideoRenderMode.placeholder;
}
