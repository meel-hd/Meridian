import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const pglite = await import(process.env.PGLITE_MODULE || '@electric-sql/pglite');
const contrib = await import(process.env.PGLITE_PG_TRGM || '@electric-sql/pglite/contrib/pg_trgm');
const db = new pglite.PGlite({ extensions: { pg_trgm: contrib.pg_trgm } });
const here = (path) => new URL(path, import.meta.url);
await db.exec(await readFile(here('../migrations/0001_catalog.sql'), 'utf8'));
await db.exec(await readFile(here('fixture.sql'), 'utf8'));
await db.exec("SET pg_trgm.word_similarity_threshold = '0.40'");
const searchTemplate = await readFile(here('../sql/search.sql'), 'utf8');
const matchTemplate = await readFile(here('../sql/matches.sql'), 'utf8');
const autocompleteTemplate = await readFile(here('../sql/autocomplete.sql'), 'utf8');
const literalPrefix = (s) => s.toLowerCase().replace(/[\\%_]/g, '\\$&') + '%';
const search = async ({
    q = '',
    publisher = null,
    architecture = null,
    minParameters = null,
    maxParameters = null,
    quantization = null,
    format = null,
    license = null,
    minSize = null,
    maxSize = null,
    task = null,
    category = null,
    provider = null,
    torrent = null,
    sort = q ? 'score' : 'popularity',
    cursor = null,
    limit = 20,
} = {}) => {
    const asc = sort === 'size_bytes';
    const date = sort === 'published_at' || sort === 'updated_at';
    const keyType = date ? 'timestamptz' : 'bigint';
    let sql = searchTemplate;
    if (date)
        sql = sql.replace(
            '__KEY__::text AS sort_value',
            `to_char(__KEY__ AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS sort_value`,
        );
    sql = sql
        .replaceAll('__MATCHES__', q ? matchTemplate : '')
        .replaceAll('__JOIN__', q ? 'JOIN matches USING(id)' : '')
        .replaceAll('__LIMITED__', 'false')
        .replaceAll('__KEY__', sort)
        .replaceAll('__TYPE__', keyType)
        .replaceAll('__COMPARE__', asc ? '>' : '<')
        .replaceAll('__ORDER__', asc ? 'ASC' : 'DESC');
    return (
        await db.query(sql, [
            q,
            publisher,
            architecture,
            minParameters,
            maxParameters,
            quantization,
            format,
            license,
            minSize,
            maxSize,
            task,
            category,
            provider,
            torrent,
            cursor?.sort_value ?? null,
            cursor?.id ?? null,
            limit,
            literalPrefix(q),
        ])
    ).rows;
};
const picks = (rows) => rows.map((r) => r.canonical_key);
assert.deepEqual(picks(await search({ q: 'Nebula' })), ['alpha', 'beta']);
assert.equal((await search({ q: 'Neblua' }))[0].canonical_key, 'alpha');
assert.deepEqual(picks(await search({ q: 'vision image' })), ['gamma']);
assert.deepEqual(picks(await search({ q: 'Open Lab' })), ['alpha', 'beta']);
assert.deepEqual(picks(await search({ q: '%' })), []);
assert.deepEqual(picks(await search({ q: '_' })), []);
assert.deepEqual(
    picks(
        await search({
            publisher: 'open lab',
            architecture: 'nebula',
            minParameters: 6e9,
            maxParameters: 8e9,
            quantization: 'q4_k_m',
            format: 'gguf',
            license: 'apache-2.0',
            minSize: 4000,
            maxSize: 5000,
            task: 'text-generation',
            category: 'language',
            provider: 'github',
            torrent: true,
        }),
    ),
    ['alpha'],
);
assert.deepEqual(picks(await search({ provider: 'github' })), ['alpha'], 'inactive source must not match');
assert.deepEqual(picks(await search({ provider: 'model-scope', torrent: false })), ['beta']);
assert.deepEqual(picks((await db.query(autocompleteTemplate, ['Neblua', 'neblua%', 10])).rows), ['alpha', 'beta']);
for (const sort of ['score', 'popularity', 'size_bytes', 'published_at', 'updated_at']) {
    const query = { sort, q: sort === 'score' ? 'Nebula' : '' };
    const expected = picks(await search(query));
    const collected = [];
    let cursor = null;
    for (let i = 0; i <= expected.length; i++) {
        const rows = await search({ ...query, limit: 1, cursor });
        if (rows.length === 0) break;
        collected.push(rows[0].canonical_key);
        cursor = rows[0];
    }
    assert.deepEqual(collected, expected, `${sort} cursor traverses ties and nulls`);
}
await db.close();
console.log(
    'PostgreSQL/pg_trgm smoke: ranking, typo tolerance, all facets, source availability, autocomplete, and five keyset orders passed',
);
