import type { AliasHeavy, CatalogEntry, CatalogResponse, OptionalAlias } from './generated/serde-aliases';
import { contentField, payloadField } from '../wire-cases';

// This project compiles the file without running it. A direct call keeps each rejection on the expression under test. An unused local could otherwise satisfy a negative assertion.
declare function expectType<T>(first: T, ...others: readonly T[]): void;

function readFirst<T extends AliasHeavy>(record: T): { record: T; label: string } {
  return { record, label: record.first ?? record.first_old };
}

const canonical = {
  first: '',
  second: '',
  third: '',
  fourth: '',
  fifth: '',
  sixth: '',
  seventh: '',
  eighth: '',
  ninth: '',
  tenth: '',
  eleventh: '',
  twelfth: '',
  thirteenth: '',
  fourteenth: '',
  fifteenth: '',
  sixteenth: '',
} satisfies AliasHeavy;
// Keep all sixteen spellings in the same constraint. Expanding each alternative eagerly produces 65,536 union members.
const old = {
  first: 'first_old',
  second: 'second_old',
  third: 'third_old',
  fourth: 'fourth_old',
  fifth: 'fifth_old',
  sixth: 'sixth_old',
  seventh: 'seventh_old',
  eighth: 'eighth_old',
  ninth: 'ninth_old',
  tenth: 'tenth_old',
  eleventh: 'eleventh_old',
  twelfth: 'twelfth_old',
  thirteenth: 'thirteenth_old',
  fourteenth: 'fourteenth_old',
  fifteenth: 'fifteenth_old',
  sixteenth: 'sixteenth_old',
} as const satisfies { readonly [Key in keyof typeof canonical]: `${Key}_old` };
const aliases = {
  [old.first]: '',
  [old.second]: '',
  [old.third]: '',
  [old.fourth]: '',
  [old.fifth]: '',
  [old.sixth]: '',
  [old.seventh]: '',
  [old.eighth]: '',
  [old.ninth]: '',
  [old.tenth]: '',
  [old.eleventh]: '',
  [old.twelfth]: '',
  [old.thirteenth]: '',
  [old.fourteenth]: '',
  [old.fifteenth]: '',
  [old.sixteenth]: '',
} satisfies AliasHeavy;
const primary = readFirst(canonical);
const alternative = readFirst(aliases);
expectType<string>(primary.label, alternative.label);
expectType<typeof canonical>(primary.record);
expectType<typeof aliases>(alternative.record);
// @ts-expect-error serde rejects duplicate spellings for one field.
expectType<AliasHeavy>({ ...canonical, [old.first]: '' });
// @ts-expect-error a required field must use one accepted spelling.
expectType<AliasHeavy>({});

// Open records with only optional spellings deliberately use a wider static type. The runtime validator still rejects duplicate spellings.
const alternate = 'value_old' satisfies keyof OptionalAlias;
expectType<OptionalAlias>({}, { [payloadField]: '' }, { [alternate]: '' }, { [payloadField]: '', [alternate]: '' });
declare const missingRecord: undefined;
// @ts-expect-error serde requires an object even when every field is optional.
expectType<OptionalAlias>(missingRecord);

declare const raw: CatalogResponse;

type ReadonlyFields<T> = { readonly [Field in keyof T]: ReadonlyFields<T[Field]> };
const mappedEntries = raw.entries.map((entry: ReadonlyFields<CatalogEntry>) => ({
  id: entry.modelId ?? entry.model_id,
  inputCost: entry.modelPricing?.inputCost ?? entry.modelPricing?.input_cost,
  provider: entry.providerInfo?.displayName ?? entry.providerInfo?.display_name,
  tools: entry.modelCapability?.supportsTools ?? entry.modelCapability?.supports_tools,
  thinking:
    entry.modelThinking && 'configured' in entry.modelThinking
      ? (entry.modelThinking.configured.effortLevels ?? entry.modelThinking.configured.effort_levels)
      : entry.modelThinking?.extensible.effort_levels,
  limits: entry.modelLimits?.maxInputTokens ?? entry.modelLimits?.max_input_tokens,
  label: entry.modelMetadata?.displayLabel ?? entry.modelMetadata?.display_label,
}));

interface Presentation {
  readonly id: string | null | undefined;
  readonly inputCost: number | null | undefined;
  readonly provider: string | null | undefined;
  readonly tools: boolean | null | undefined;
  readonly thinking: readonly string[] | null | undefined;
  readonly limits: number | null | undefined;
  readonly label: string | null | undefined;
}
expectType<readonly Presentation[]>(mappedEntries);

function consumeEntry(entry: ReadonlyFields<Pick<CatalogEntry, 'modelId' | 'modelPricing'>>) {
  return entry.modelPricing?.outputCost;
}

expectType<{ modelId?: string | null }[]>(raw.entries);
type EntryPresentation = Pick<CatalogEntry, 'modelId' | 'modelPricing' | 'modelThinking' | 'modelLimits' | 'modelMetadata'>;
expectType<EntryPresentation[]>(raw.entries);

interface QueryResult<T> {
  readonly [contentField]: T;
}
function consumeQuery<T extends { readonly entries: readonly CatalogEntry[] }>(query: QueryResult<T>) {
  return query.data.entries.map(consumeEntry);
}

const queryResult: QueryResult<CatalogResponse> = { [contentField]: raw };
expectType<(number | null | undefined)[]>(consumeQuery(queryResult));
