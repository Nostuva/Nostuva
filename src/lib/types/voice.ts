export type VoiceCodec = "opus";
export type VoiceSource = "microphone" | "system";
export type TranscriptStatus = "none" | "pending" | "ready" | "failed";

export interface VoiceMeta {
  memory_id: string;
  attachment_id: string | null;
  duration_ms: number;
  sample_rate: number;
  channels: number;
  codec: VoiceCodec;
  source: VoiceSource;
  waveform: string | null;
  transcript: string | null;
  transcript_status: TranscriptStatus;
  created_at: number;
  updated_at: number;
}
