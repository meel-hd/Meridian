import type { ReactNode } from 'react';

type Guide = {
    slug: string;
    title: string;
    description: string;
    sections: [string, string, ReactNode][];
};

const endpoints: [string, string][] = [
    ['search', 'Search and filter the catalog.'],
    ['autocomplete', 'Suggest models for a partial query.'],
    ['models/{id}', 'Get a model and its upstream sources.'],
    ['models/{id}/revisions', 'List known revisions for a model.'],
    ['models/{id}/revisions/{revision}/files', 'List files. Use the revision ID returned by the API.'],
    ['models/{id}/variants', 'List related models when the publisher identifies a base model.'],
    ['models/{id}/torrents', 'List published torrents for a model.'],
    ['publishers', 'Find publishers by name.'],
    ['trending', 'Browse models ordered by upstream popularity.'],
    ['recent', 'Browse models ordered by publication date.'],
    ['providers', 'List supported repositories.'],
];

const guides: Guide[] = [
    {
        slug: 'index-usage',
        title: 'Using the index',
        description: 'Find a model, compare releases, and choose where to download it.',
        sections: [
            [
                'find',
                'Find a model',
                <p>
                    Start in <a href="/search">Explore</a>. Search by model or publisher name, then narrow the results
                    by task, license, file format, quantization, or source. Turn on the torrent filter only if you
                    specifically want a community mirror.
                </p>,
            ],
            [
                'compare',
                'Read a model page',
                <p>
                    Check the publisher, exact revision, license, and file sizes. A quantized release may need less
                    memory than the original. Hardware figures are estimates, and missing metadata means the source
                    didn’t provide enough information.
                </p>,
            ],
            [
                'download',
                'Choose a download source',
                <p>
                    Use the original repository when you can. If there’s a community mirror, open its magnet link or
                    .torrent file in a BitTorrent client. Meridian indexes the links and metadata; the publisher or
                    torrent peers send the files. See <a href="/docs/verification">how to check a download</a>.
                </p>,
            ],
        ],
    },
    {
        slug: 'submission',
        title: 'Submitting a torrent',
        description: 'Add a community mirror for a specific release. No account is required.',
        sections: [
            [
                'requirements',
                'What you need',
                <ul>
                    <li>An original Hugging Face, ModelScope, or GitHub model repository URL.</li>
                    <li>
                        The exact revision: a full 40-character commit hash for Hugging Face or ModelScope, or the exact
                        GitHub release tag.
                    </li>
                    <li>
                        The matching .torrent metadata file, up to 2 MiB. A matching magnet link is optional; a magnet
                        on its own isn’t accepted.
                    </li>
                    <li>Permission to redistribute that release and a client ready to seed the files.</li>
                </ul>,
            ],
            [
                'send',
                'Send it for review',
                <p>
                    Open <a href="/submit">Submit a torrent</a>, enter the repository and revision, attach the metadata
                    file, and confirm the license and initial seeding. If you haven’t made the file yet, follow{' '}
                    <a href="/docs/torrent-preparation">the preparation guide</a>.
                </p>,
            ],
            [
                'review',
                'What happens next',
                <p>
                    Meridian checks for duplicates and checks the torrent against available upstream metadata. A
                    moderator reviews the submission before it can appear publicly. Keep seeding while it’s under
                    review. If a published listing is wrong or unauthorized, use <a href="/report">Report a torrent</a>.
                </p>,
            ],
        ],
    },
    {
        slug: 'torrent-preparation',
        title: 'Preparing a torrent',
        description: 'Create and seed a mirror without changing the publisher’s files.',
        sections: [
            [
                'license',
                'Confirm you can redistribute it',
                <p>
                    Read the license for the exact release you’re mirroring. Being able to download the weights does not
                    automatically give you permission to share them. Keep any required license or attribution files and
                    don’t mirror files you aren’t authorized to redistribute.
                </p>,
            ],
            [
                'files',
                'Gather the original files',
                <p>
                    Download the files for one release from the publisher. Keep the original filenames and relative
                    paths. Include all shards for the variant you’re sharing. If the publisher supplies checksums,
                    compare them with your local files before making the torrent.
                </p>,
            ],
            [
                'create',
                'Create, recheck, and seed',
                <ol>
                    <li>
                        In your BitTorrent client, create a torrent from the original file or directory. Keep the
                        torrent’s paths aligned with the upstream listing.
                    </li>
                    <li>
                        Save the .torrent metadata file. If you also copy a magnet link, take it from that same torrent.
                    </li>
                    <li>
                        Point your client at the existing files, run its recheck, then start seeding. Keep the client
                        available so other peers can get the files.
                    </li>
                    <li>
                        Follow <a href="/docs/submission">the submission guide</a>. Send the .torrent metadata, not the
                        model weights.
                    </li>
                </ol>,
            ],
        ],
    },
    {
        slug: 'verification',
        title: 'Verifying downloads',
        description: 'Understand what the badges prove and what to check yourself.',
        sections: [
            [
                'badges',
                'What the badges mean',
                <dl>
                    <dt>Community approved</dt>
                    <dd>The listing was approved for publication. That does not verify the contents.</dd>
                    <dt>Metadata validated</dt>
                    <dd>
                        The listed files match upstream metadata such as paths and sizes. That does not prove the files
                        contain identical bytes.
                    </dd>
                    <dt>Cryptographically verified</dt>
                    <dd>
                        Independent, trusted evidence links the torrent to the original artifacts. It is not a guarantee
                        that the model itself is safe to run.
                    </dd>
                </dl>,
            ],
            [
                'checksums',
                'Compare with a trusted publisher checksum',
                <p>
                    When the publisher supplies a checksum for the exact file and revision, compare it with the checksum
                    of your download before loading it. A torrent client’s integrity check shows the files match the
                    torrent, not who published those bytes. If the checksum doesn’t match, don’t use the file.
                </p>,
            ],
            [
                'availability',
                'When a mirror is unavailable',
                <p>
                    Unknown seed counts don’t mean there are zero seeds, but a listing isn’t a promise that peers are
                    online. Try the original repository. If the listing is misleading, broken, or unauthorized,{' '}
                    <a href="/report">report it</a>.
                </p>,
            ],
        ],
    },
    {
        slug: 'api',
        title: 'Public API',
        description: 'Use Meridian’s catalog from scripts and applications.',
        sections: [
            [
                'quickstart',
                'Quick start',
                <>
                    <p>
                        The deployed application serves a public, read-only JSON API under <code>/api/v1</code>. It
                        doesn’t require an API key. The private UI preview doesn’t expose the full live API.
                    </p>
                    <pre>
                        <code>GET /api/v1/search?q=llama&amp;format=gguf&amp;limit=20</code>
                    </pre>
                </>,
            ],
            [
                'filter',
                'Filters and pagination',
                <p>
                    Search accepts filters such as <code>provider</code>, <code>publisher</code>, <code>license</code>,{' '}
                    <code>format</code>, <code>quantization</code>, <code>task</code>, and <code>torrent=true</code>.
                    For paginated responses, read <code>results</code> and send an unchanged, URL-encoded{' '}
                    <code>next_cursor</code> as <code>cursor</code> with the same query. Stop when the cursor is null.
                    Back off on HTTP 429.
                </p>,
            ],
            [
                'endpoints',
                'Endpoints',
                <dl className="mi-doc-endpoints">
                    {endpoints.map(([path, description]) => (
                        <div key={path}>
                            <dt>
                                <code>GET /api/v1/{path}</code>
                            </dt>
                            <dd>{description}</dd>
                        </div>
                    ))}
                </dl>,
            ],
        ],
    },
];

export default function MeridianDocs({ guide }: { guide?: string }) {
    const index = guides.findIndex((entry) => entry.slug === guide);
    const active = guides[index];
    const previous = guides[index - 1];
    const next = guides[index + 1];
    return (
        <div className="mi-shell mi-page mi-docs">
            <nav aria-label="Documentation" className="mi-doc-nav">
                <a href="/docs" aria-current={active ? undefined : 'page'}>
                    Overview
                </a>
                {guides.map((entry) => (
                    <a
                        key={entry.slug}
                        href={'/docs/' + entry.slug}
                        aria-current={entry.slug === guide ? 'page' : undefined}
                    >
                        {entry.title}
                    </a>
                ))}
            </nav>
            {active ? (
                <article className="mi-doc-main">
                    <div className="mi-intro">
                        <h1>{active.title}</h1>
                        <p>{active.description}</p>
                    </div>
                    <nav aria-label="On this page" className="mi-doc-contents">
                        {active.sections.map(([id, title]) => (
                            <a key={id} href={'#' + id}>
                                {title}
                            </a>
                        ))}
                    </nav>
                    {active.sections.map(([id, title, body]) => (
                        <section className="mi-doc-section mi-rich" key={id} aria-labelledby={id}>
                            <h2 id={id}>{title}</h2>
                            {body}
                        </section>
                    ))}
                    <nav aria-label="Adjacent guides" className="mi-doc-adjacent">
                        <a href={previous ? '/docs/' + previous.slug : '/docs'}>← {previous?.title ?? 'Overview'}</a>
                        {next && <a href={'/docs/' + next.slug}>{next.title} →</a>}
                    </nav>
                </article>
            ) : (
                <div className="mi-doc-main">
                    <div className="mi-intro">
                        <h1>Documentation</h1>
                        <p>Find open-weight models, check what you download, or contribute a mirror.</p>
                    </div>
                    <ul className="mi-doc-cards">
                        {guides.map((entry) => (
                            <li key={entry.slug}>
                                <a href={'/docs/' + entry.slug}>
                                    <div>
                                        <h2>{entry.title}</h2>
                                        <p>{entry.description}</p>
                                    </div>
                                    <span aria-hidden="true">↗</span>
                                </a>
                            </li>
                        ))}
                    </ul>
                </div>
            )}
        </div>
    );
}
