enum VideoRenderMode {
  placeholder,
  native,
  fallback,
}

VideoRenderMode chooseVideoRenderMode({
  required bool hasRenderer,
  required bool hasFallbackFrame,
}) {
  if (hasRenderer) return VideoRenderMode.native;
  if (hasFallbackFrame) return VideoRenderMode.fallback;
  return VideoRenderMode.placeholder;
}
