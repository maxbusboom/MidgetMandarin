// Generated from engine/src/commands.rs and the engine's types by
// `npm run gen:types`. Do not edit: change the Rust and regenerate.

export type LibraryEntry = {
  id: number;
  filename: string;
  title: string;
  added_at: string;
  page_count: number | null;
  character_set: "simplified" | "traditional";
};

export type ImportOutcome = {
  imported: Array<LibraryEntry>;
  errors: Array<string>;
};

export type DocumentText = {
  title: string;
  character_set: "simplified" | "traditional";
  page_count: number | null;
  extracted_text: string;
  /**
   * Per-page interleaved text/image blocks for the reflow view — opaque
   * JSON parsed straight from what's stored (see sidecar::ExtractResult).
   * The interface knows its shape (Reader.tsx), so it's `unknown` here.
   */
  content_blocks: unknown;
  /**
   * Paragraphs the AI splitter is still working on (Settings → Word
   * splitter → your AI model); 0 otherwise. Progress arrives as
   * `ai-split-progress` events.
   */
  ai_split_pending: number;
};

export type Sense = {
  simplified: string;
  traditional: string;
  pinyin: string;
  definitions: Array<string>;
  source: "paper" | "user" | "cedict" | "wiktionary" | "wikidata" | "unihan";
  /**
   * "word" | "idiom" | "proverb" | "phrase" | "char" | "name" | "term"
   */
  kind: string;
  /**
   * Set when this headword is already in the user's vocab list.
   */
  vocab_id: number | null;
};

export type Piece = {
  text: string;
  pinyin: string;
  gloss: string;
  /**
   * "" when no dictionary gave the gloss.
   */
  source: "paper" | "user" | "cedict" | "wiktionary" | "wikidata" | "unihan" | "";
};

export type LookupResult = {
  word: string;
  senses: Array<Sense>;
  /**
   * Specialist meanings CC-CEDICT doesn't cover, shown collapsed.
   */
  more: Array<Sense>;
  /**
   * Longer dictionary entries the clicked word is part of.
   */
  phrases: Array<Piece>;
  /**
   * Breakdown into words (only when that differs from the characters).
   */
  words: Array<Piece>;
  /**
   * Breakdown into characters, with reading-aware meanings.
   */
  chars: Array<Piece>;
  literal: string | null;
  origin: string | null;
  is_idiom: boolean;
};

export type VocabEntry = {
  id: number;
  simplified: string;
  traditional: string;
  pinyin: string;
  definition: string;
  added_at: string;
};

export type ReadingSettings = {
  font_family: "sans" | "serif";
  font_size: number;
  line_height: number;
  text_width_pct: number;
};

export type SplitterOptions = {
  choice: "ltp-base" | "ltp-small" | "pkuseg" | "llm";
  /**
   * Local splitters installed, best first.
   */
  installed: Array<string>;
  ai_enabled: boolean;
  ai_has_key: boolean;
  ai_provider: string;
  ai_model: string;
};

export type AiSettings = {
  enabled: boolean;
  provider: "anthropic" | "openai";
  model: string;
};

export type ChatMessage = {
  role: "user" | "assistant";
  content: string;
};

/** Each command's arguments, as the interface sends them. */
export interface CommandArgs {
  import_pdf_paths: { paths: Array<string> };
  get_thumbnail: { id: number };
  list_library: Record<string, never>;
  get_document: { id: number };
  get_page_image: { id: number; pageNumber: number };
  delete_document: { id: number };
  lookup_word: { word: string; context?: string | null; offset?: number | null; docId?: number | null };
  save_correction: { term: string; pinyin: string; english: string };
  delete_correction: { term: string };
  add_vocab: { simplified: string; traditional: string; pinyin: string; definition: string; sourceDocId?: number | null };
  remove_vocab: { id: number };
  list_vocab: Record<string, never>;
  get_reading_settings: Record<string, never>;
  set_reading_settings: { settings: ReadingSettings };
  get_splitter_options: Record<string, never>;
  set_splitter: { choice: string };
  get_ai_settings: Record<string, never>;
  set_ai_settings: { settings: AiSettings };
  save_api_key: { provider: string; key: string };
  has_api_key: { provider: string };
  delete_api_key: { provider: string };
  ai_chat: { docId?: number | null; messages: Array<ChatMessage> };
  ai_use_in_sentence: { word: string };
  ai_explain_span: { span: string; context: string };
  sidecar_health: Record<string, never>;
  import_pdf: Record<string, never>;
  export_vocab_to_anki: Record<string, never>;
}

/** Each command's result. */
export interface CommandResults {
  import_pdf_paths: ImportOutcome;
  get_thumbnail: string;
  list_library: Array<LibraryEntry>;
  get_document: DocumentText;
  get_page_image: unknown;
  delete_document: null;
  lookup_word: LookupResult;
  save_correction: null;
  delete_correction: null;
  add_vocab: VocabEntry;
  remove_vocab: null;
  list_vocab: Array<VocabEntry>;
  get_reading_settings: ReadingSettings;
  set_reading_settings: null;
  get_splitter_options: SplitterOptions;
  set_splitter: null;
  get_ai_settings: AiSettings;
  set_ai_settings: null;
  save_api_key: null;
  has_api_key: boolean;
  delete_api_key: null;
  ai_chat: string;
  ai_use_in_sentence: string;
  ai_explain_span: string;
  sidecar_health: unknown;
  import_pdf: LibraryEntry;
  export_vocab_to_anki: string;
}

/** Every command the engine answers. */
export type Command = keyof CommandArgs;
