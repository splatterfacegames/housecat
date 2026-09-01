export function shouldApplyVoiceContext(
  requestedSegmentId: string,
  currentSegmentId: string | undefined,
  cancelled: boolean,
): boolean {
  return !cancelled && requestedSegmentId === currentSegmentId;
}
