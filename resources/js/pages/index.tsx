import '../../css/meridian.css';
import { Link } from '@inertiajs/react';
import { useEffect, useId, useRef, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import HeroTerrain from '../components/HeroTerrain';
import MeridianDocs from '../components/MeridianDocs';

type Torrent = {
    id: string;
    name?: string;
    magnet?: string;
    metadata_url?: string;
    state?: string;
    seeders?: number;
    leechers?: number;
    bytes?: number;
};
type File = {
    path: string;
    size?: number;
    size_bytes?: number;
    checksum?: string;
    sha256?: string;
    url?: string;
    format?: string;
    quantization?: string;
};
type Model = {
    id: string;
    name: string;
    publisher: string;
    slug?: string;
    href?: string;
    description?: string;
    url?: string;
    upstream_url?: string;
    provider?: string;
    license?: string;
    task?: string;
    architecture?: string;
    downloads?: number;
    updated_at?: string;
    published_at?: string;
    parameter_count?: number;
    parameters?: number;
    size_bytes?: number;
    formats?: string[];
    quantizations?: string[];
    files?: File[];
    torrents?: Torrent[];
    revision?: string;
    revisions?: { id: string | number; url?: string; revision?: string; variant?: string }[];
    variants?: Model[];
    sources?: { name: string; url: string }[];
    model_card_text?: string;
    model_card?: string;
    estimated_vram_bytes?: number;
};
type AdminRow = {
    id: string;
    name?: string;
    title?: string;
    status?: string;
    state?: string;
    description?: string;
    detail?: string;
    revision?: string;
    frequency?: number;
    enabled?: boolean;
    reason?: string;
    model_id?: string;
    url?: string;
    created_at?: string;
    provider?: string;
    source_url?: string;
    license?: string;
    evidence?: string;
};
const adminSections = [
    ['overview', 'Overview'],
    ['providers', 'Providers and schedules'],
    ['jobs', 'Indexing jobs'],
    ['pending', 'Pending submissions'],
    ['published', 'Published torrents'],
    ['reports', 'Reports'],
    ['models', 'Model metadata'],
    ['audit', 'Audit log'],
] as const;
type AdminSection = (typeof adminSections)[number][0];
type AdminData = {
    section?: AdminSection;
    counts?: Record<string, number>;
    health?: { database?: string; scheduler?: string; memory?: string | null };
    providers?: AdminRow[];
    jobs?: AdminRow[];
    pending?: AdminRow[];
    published?: AdminRow[];
    reports?: AdminRow[];
    audit?: AdminRow[];
    models?: AdminRow[];
};
type IndexStats = {
    models?: number;
    torrents?: number;
};
type Props = {
    view?: string;
    docsGuide?: string;
    models?: Model[];
    model?: Model;
    query?: string;
    filters?: Record<string, string>;
    next?: string;
    matchesLimited?: boolean;
    publisher?: string;
    stats?: IndexStats;
    turnstileKey?: string;
    admin?: AdminData;
    error?: string;
    notice?: string;
    csrfToken?: string;
    title?: string;
    reportingId?: string;
    publicLinks?: { donate?: string; sponsor?: string; github?: string };
};
type IconName =
    | 'search'
    | 'up'
    | 'down'
    | 'arrow'
    | 'out'
    | 'layers'
    | 'sun'
    | 'moon'
    | 'download'
    | 'file'
    | 'check'
    | 'menu'
    | 'close'
    | 'spark'
    | 'clock'
    | 'heart'
    | 'github'
    | 'link';
function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
    const paths: Record<IconName, string> = {
        search: 'M21 21l-4.35-4.35m2.35-5.65a8 8 0 1 1-16 0 8 8 0 0 1 16 0z',
        up: 'M12 19V5m-7 7 7-7 7 7',
        down: 'M12 5v14m-7-7 7 7 7-7',
        arrow: 'M5 12h14m-7-7 7 7-7 7',
        out: 'M13 5h6v6m0-6l-9 9m7-1v6H5V7h6',
        layers: 'm12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5',
        sun: 'M12 2v2m0 16v2M2 12h2m16 0h2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4m0-14.2-1.4 1.4M6.3 17.7l-1.4 1.4M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0z',
        moon: 'M20.9 14.5A9 9 0 0 1 9.5 3.1 9 9 0 1 0 20.9 14.5Z',
        download: 'M12 3v12m-5-5 5 5 5-5m-13 8v3h16v-3',
        file: 'M13 3H5v18h14V9l-6-6Zm0 0v6h6M8 14h8m-8 3h6',
        check: 'm5 12 4 4L19 6',
        menu: 'M4 7h16M4 12h16M4 17h16',
        close: 'm6 6 12 12M18 6 6 18',
        spark: 'm12 2 2.3 7.7L22 12l-7.7 2.3L12 22l-2.3-7.7L2 12l7.7-2.3L12 2z',
        heart: 'M20.8 9.2c0-2.6-1.9-4.3-4.2-4.3-1.7 0-3.2.9-4.6 2.6C10.6 5.8 9.1 4.9 7.4 4.9c-2.3 0-4.2 1.7-4.2 4.3 0 3.1 3.6 6.6 8.8 10.1 5.2-3.5 8.8-7 8.8-10.1Z',
        clock: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Zm-9-5v5l4 2',
        github: 'M9 19c-4 1-4-2-6-2m12 5v-3.3l.1-.2c0-.9-.5-1.4-1-1.7 3-.3 6.1-1.4 6.1-6.4a4.9 4.9 0 0 0-1.3-3.4c.2-.8.2-1.8-.2-3-1.2-.3-3.6 1.2-3.6 1.2-2-.5-4.2-.5-6.2 0 0 0-2.4-1.5-3.6-1.2-.4 1.2-.4 2.2-.2 3a4.9 4.9 0 0 0-1.3 3.4c0 5 3.1 6.1 6.1 6.4-.5.3-1 1-1 1.7V22',
        link: 'M10 13a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.7-5.7l-1.7 1.7m2.4 4.6a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.7 5.7l1.7-1.7',
    };
    return (
        <svg
            width={size}
            height={size}
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
        >
            <path d={paths[name]} />
        </svg>
    );
}
const short = (n?: number) =>
    typeof n === 'number' && Number.isFinite(n)
        ? new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }).format(n)
        : 'Unknown';
const shortDown = (n?: number) => {
    if (typeof n !== 'number' || !Number.isFinite(n)) return '—';
    const tiers = ['K', 'M', 'B', 'T'];
    const tier = Math.min(tiers.length, Math.floor(Math.log10(Math.max(n, 1)) / 3));
    return tier === 0 ? Math.floor(n).toLocaleString('en') : `${Math.floor(n / 1000 ** tier)}${tiers[tier - 1]}`;
};
const bytes = (n?: number) =>
    typeof n === 'number' && Number.isFinite(n) && n >= 0
        ? n === 0
            ? '0 B'
            : n < 1000
              ? `${n} B`
              : `${(n / 1000 ** Math.min(4, Math.floor(Math.log10(n) / 3))).toLocaleString('en', { maximumFractionDigits: 1 })} ${['B', 'kB', 'MB', 'GB', 'TB'][Math.min(4, Math.floor(Math.log10(n) / 3))]}`
        : 'Unknown';
const date = (value?: string) =>
    value && Number.isFinite(Date.parse(value))
        ? new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric', year: 'numeric', timeZone: 'UTC' }).format(
              new Date(value),
          )
        : 'Unknown';
const getHref = (m: Model) => local(m.href) ?? `/models/${encodeURIComponent(m.slug || m.id)}`;
function local(value?: string) {
    if (!value?.startsWith('/') || value.startsWith('//')) return undefined;
    return Array.from(value).some((character) => {
        const code = character.charCodeAt(0);
        return code <= 32 || code === 127 || character === '\\';
    })
        ? undefined
        : value;
}
function external(value?: string) {
    if (!value) return undefined;
    try {
        const u = new URL(value);
        return u.protocol === 'https:' && !u.username && !u.password ? u.href : undefined;
    } catch {
        return undefined;
    }
}
function magnet(value?: string) {
    return value && /^magnet:\?xt=urn:(?:btih|btmh):[a-z0-9%&=_:.+-]+$/i.test(value) ? value : undefined;
}
const tags: [string, string][] = [
    ['q=llama', 'Llama'],
    ['q=Qwen', 'Qwen'],
    ['q=GGUF', 'GGUF'],
    ['task=text-generation', 'Text generation'],
    ['task=text-to-image', 'Image generation'],
];
const docTitle: Record<string, string> = {
    search: 'Search models',
    trending: 'Trending models',
    recent: 'Recently published',
    publisher: 'Publisher',
    submit: 'Submit a torrent',
    report: 'Report a torrent',
    docs: 'Documentation',
    about: 'About Meridian',
    privacy: 'Privacy Policy',
    terms: 'Terms of Use',
    admin: 'Administration',
    login: 'Administrator sign-in',
};
function Brand() {
    return (
        <a href="/" className="mi-brand" aria-label="Meridian home">
            <svg className="mi-symbol" viewBox="0 0 128 128" aria-hidden="true" focusable="false">
                <g fill="none" stroke="currentColor" strokeWidth="12" strokeLinecap="round">
                    <path d="M96 28A48 48 0 1 0 108 83" />
                    <path d="M78 43A25 25 0 1 0 84 78" />
                </g>
                <circle cx="104" cy="51" r="9" fill="currentColor" />
            </svg>
            Meridian
        </a>
    );
}
function Frame({ children, view, github }: { children: ReactNode; view: string; github?: string }) {
    const [dark, setDark] = useState(false),
        [open, toggle] = useState(false);
    const navigation = useRef<HTMLDialogElement>(null);
    const navigationId = useId();
    useEffect(() => {
        let p: string | null = null;
        try {
            p = localStorage.getItem('meridian-theme');
        } catch {}
        const isDark = p ? 'dark' === p : window.matchMedia('(prefers-color-scheme: dark)').matches;
        setDark(isDark);
        document.documentElement.dataset.miTheme = isDark ? 'dark' : 'light';
    }, []);
    useEffect(() => {
        const desktop = window.matchMedia('(min-width: 641px)');
        function closeOnDesktop() {
            if (desktop.matches && navigation.current?.open) navigation.current.close();
        }
        desktop.addEventListener('change', closeOnDesktop);
        return () => desktop.removeEventListener('change', closeOnDesktop);
    }, []);
    function switchTheme() {
        const value = !dark;
        setDark(value);
        document.documentElement.dataset.miTheme = value ? 'dark' : 'light';
        try {
            localStorage.setItem('meridian-theme', value ? 'dark' : 'light');
        } catch {}
    }
    return (
        <div className="mi-root">
            <a className="mi-skip" href="#main">
                Skip to content
            </a>
            <header className="mi-header">
                <div className="mi-head-inner">
                    <div className="mi-header-brand">
                        <Brand />
                        <span className="mi-beta-badge">Beta</span>
                    </div>
                    <nav aria-label="Primary" className="mi-nav">
                        <a aria-current={view === 'search' ? 'page' : undefined} href="/search">
                            Explore
                        </a>
                        <a aria-current={view === 'trending' ? 'page' : undefined} href="/trending">
                            Trending
                        </a>
                        <a aria-current={view === 'docs' ? 'page' : undefined} href="/docs">
                            Docs
                        </a>
                    </nav>
                    <div className="mi-header-actions">
                        <button
                            type="button"
                            className="mi-icon-button mi-desktop-theme"
                            aria-label={`Switch to ${dark ? 'light' : 'dark'} theme`}
                            onClick={switchTheme}
                        >
                            <Icon name={dark ? 'sun' : 'moon'} />
                        </button>
                        <a className="mi-button mi-button-quiet mi-header-submit" href="/submit">
                            <Icon name="up" size={16} /> Submit torrent
                        </a>
                        <button
                            className="mi-icon-button mi-menu"
                            type="button"
                            aria-expanded={open}
                            aria-controls={navigationId}
                            aria-haspopup="dialog"
                            aria-label="Open navigation"
                            onClick={() => {
                                navigation.current?.showModal();
                                toggle(true);
                            }}
                        >
                            <Icon name="menu" />
                        </button>
                    </div>
                </div>
                <dialog
                    className="mi-nav-popup"
                    ref={navigation}
                    id={navigationId}
                    aria-label="Navigation menu"
                    onClose={() => toggle(false)}
                    onClick={(event) => {
                        if (event.target === event.currentTarget) navigation.current?.close();
                    }}
                >
                    <div className="mi-nav-popup-inner">
                        <button
                            type="button"
                            className="mi-icon-button mi-popup-close"
                            aria-label="Close navigation"
                            onClick={() => navigation.current?.close()}
                        >
                            <Icon name="close" />
                        </button>
                        <nav aria-label="Mobile navigation">
                            {(
                                [
                                    ['/search', 'Explore', 'search', 'search'],
                                    ['/trending', 'Trending', 'trending', 'spark'],
                                    ['/recent', 'Recently published', 'recent', 'clock'],
                                    ['/docs', 'Docs', 'docs', 'file'],
                                    ['/about', 'About', 'about', 'layers'],
                                ] as const
                            ).map(([href, label, current, icon]) => (
                                <a key={href} href={href} aria-current={view === current ? 'page' : undefined}>
                                    <Icon name={icon} size={17} /> {label}
                                </a>
                            ))}
                        </nav>
                        <div className="mi-popup-actions">
                            <a className="mi-button mi-button-primary" href="/submit">
                                <Icon name="up" size={16} /> Submit a torrent
                            </a>
                            <button
                                type="button"
                                className="mi-icon-button mi-menu-theme"
                                aria-label={dark ? 'Light mode' : 'Dark mode'}
                                onClick={switchTheme}
                            >
                                <Icon name={dark ? 'sun' : 'moon'} size={18} />
                            </button>
                        </div>
                    </div>
                </dialog>
            </header>
            <main id="main" tabIndex={-1}>
                {children}
            </main>
            <footer className="mi-footer">
                <div className="mi-footer-inner">
                    <div className="mi-footer-brand">
                        <Brand />
                        <p>Decentralized search for open-weight AI models.</p>
                        <small>An independent model index.</small>
                    </div>
                    <nav aria-label="Footer">
                        {[
                            ['/search', 'Explore'],
                            ['/trending', 'Trending'],
                            ['/about', 'About'],
                            ['/docs', 'Docs'],
                            ...(github ? [[github, 'GitHub']] : []),
                            ['/privacy', 'Privacy'],
                            ['/terms', 'Terms'],
                        ].map(([href, label]) => (
                            <a key={label} href={href} rel={label === 'GitHub' ? 'noreferrer' : undefined}>
                                <span>{label}</span>
                                <svg
                                    width="19"
                                    height="19"
                                    viewBox="0 0 24 24"
                                    fill="none"
                                    stroke="currentColor"
                                    strokeWidth="1.6"
                                    aria-hidden="true"
                                >
                                    <path d="m9 6 6 6-6 6" />
                                </svg>
                            </a>
                        ))}
                    </nav>
                </div>
            </footer>
        </div>
    );
}
function SearchBox({ initial = '', hero = false }: { initial?: string; hero?: boolean }) {
    const id = useId(),
        [value, setValue] = useState(initial),
        [choices, setChoices] = useState<{ id?: string; name: string }[]>([]);
    useEffect(() => {
        const q = value.trim();
        if (q.length < 2) {
            setChoices([]);
            return;
        }
        const controller = new AbortController();
        const h = window.setTimeout(async () => {
            try {
                const res = await fetch(`/api/v1/autocomplete?q=${encodeURIComponent(q)}&limit=5`, {
                    signal: controller.signal,
                    headers: { Accept: 'application/json' },
                });
                if (!res.ok) return;
                const payload = await res.json();
                const items = Array.isArray(payload)
                    ? payload
                    : (payload?.models ?? payload?.items ?? payload?.results ?? payload?.data);
                if (Array.isArray(items))
                    setChoices(
                        items
                            .flatMap((i) =>
                                typeof i?.name === 'string'
                                    ? [{ name: i.name, id: typeof i.id === 'string' ? i.id : undefined }]
                                    : [],
                            )
                            .slice(0, 5),
                    );
            } catch {}
        }, 270);
        return () => {
            window.clearTimeout(h);
            controller.abort();
        };
    }, [value]);
    return (
        <form className={`mi-search ${hero ? 'mi-search-hero' : ''}`} action="/search" role="search">
            <label className="mi-sr" htmlFor={id}>
                Search models
            </label>
            <Icon name="search" size={21} />
            <input
                id={id}
                name="q"
                value={value}
                onChange={(e) => setValue(e.target.value)}
                placeholder="Search models, publishers, or formats"
                list={id + '-ideas'}
                autoComplete="off"
                maxLength={160}
            />
            <datalist id={id + '-ideas'}>
                {choices.map((c) => (
                    <option key={c.id ?? c.name} value={c.name} />
                ))}
            </datalist>
            <button className="mi-button mi-button-primary" type="submit">
                Search <Icon name="arrow" size={17} />
            </button>
        </form>
    );
}
function ModelCard({ m }: { m: Model }) {
    const labels = [m.task, m.license, m.provider].filter(Boolean);
    return (
        <article className="mi-model">
            <div className="mi-model-head">
                <span className="mi-model-icon">
                    <Icon name="layers" size={18} />
                </span>
                <div className="mi-model-id">
                    <a href={`/publishers/${encodeURIComponent(m.publisher)}`} className="mi-meta-link">
                        {m.publisher}
                    </a>
                    <h3>
                        <a href={getHref(m)}>{m.name}</a>
                    </h3>
                </div>
                <a className="mi-model-arrow" aria-label={`Open ${m.name}`} href={getHref(m)}>
                    <Icon name="out" size={17} />
                </a>
            </div>
            {m.description && <p className="mi-card-desc">{m.description}</p>}
            <div className="mi-model-foot">
                <div className="mi-chips">
                    {labels.map((l, i) => (
                        <span className="mi-chip" key={i}>
                            {l}
                        </span>
                    ))}
                </div>
                {typeof m.downloads === 'number' && (
                    <span className="mi-stat">
                        <Icon name="download" size={14} />
                        {short(m.downloads)}
                        <span className="mi-sr"> upstream downloads</span>
                    </span>
                )}
            </div>
        </article>
    );
}
function Empty({
    heading = 'No models found',
    text = 'Try a broader search or remove a filter.',
}: {
    heading?: string;
    text?: string;
}) {
    return (
        <div className="mi-empty">
            <Icon name="search" size={24} />
            <h3>{heading}</h3>
            <p>{text}</p>
        </div>
    );
}
function Cards({ models = [] }: { models?: Model[] }) {
    return models.length ? (
        <div className="mi-model-grid">
            {models.map((m) => (
                <ModelCard key={m.id} m={m} />
            ))}
        </div>
    ) : (
        <Empty />
    );
}
function Intro({ title, description }: { title: string; description?: string }) {
    return (
        <div className="mi-intro">
            <h1>{title}</h1>
            {description && <p>{description}</p>}
        </div>
    );
}
const landingFaq: [string, string][] = [
    [
        'What does Meridian index?',
        'Model details, licenses, revisions, and links to original repositories or community BitTorrent mirrors when available.',
    ],
    [
        'Does Meridian host model weights?',
        'No. Meridian indexes metadata and links. The original publisher or the peers sharing a torrent send you the files.',
    ],
    [
        'Do I need BitTorrent or an account?',
        'No. You can search without an account and use the publisher’s download link. BitTorrent is optional.',
    ],
    [
        'How do I submit a torrent?',
        'Check that the license permits redistribution, start seeding, then submit the .torrent file and exact upstream revision. A moderator checks the listing before it appears.',
    ],
    [
        'Does an approved torrent match the original weights?',
        'Approval means the listing passed moderation. Matching filenames and sizes does not prove the files are authentic. Compare against trusted publisher checksums when available.',
    ],
];
function Support({ donate, sponsor }: { donate?: string; sponsor?: string }) {
    const [message, setMessage] = useState('');
    async function copyLink() {
        try {
            await navigator.clipboard.writeText(new URL('/', window.location.origin).href);
            setMessage('Link copied.');
        } catch {
            setMessage('Copy the site address from your browser to share it.');
        }
    }
    return (
        <section className="mi-landing-section mi-landing-support" aria-labelledby="meridian-support">
            <span className="mi-support-mark">
                <Icon name="heart" size={29} />
            </span>
            <div>
                <h2 id="meridian-support">Support Meridian</h2>
                <p>
                    {donate || sponsor
                        ? 'Help keep the index independent and maintained.'
                        : 'Help people find Meridian by spreading the word.'}
                </p>
                {message && (
                    <p className="mi-small" role="status">
                        {message}
                    </p>
                )}
            </div>
            <div className="mi-actions mi-support-actions">
                {donate && (
                    <a className="mi-button mi-button-primary" href={donate} rel="noreferrer">
                        Donate
                        <Icon name="heart" size={17} />
                    </a>
                )}
                {sponsor && (
                    <a className="mi-button mi-button-quiet" href={sponsor} rel="noreferrer">
                        Sponsor
                        <Icon name="out" size={17} />
                    </a>
                )}
                {!donate && !sponsor && (
                    <button className="mi-button mi-button-quiet" type="button" onClick={() => void copyLink()}>
                        <Icon name="link" size={16} /> Copy link
                    </button>
                )}
            </div>
        </section>
    );
}
function Home({ models, publicLinks, stats }: Props) {
    const donate = external(publicLinks?.donate);
    const sponsor = external(publicLinks?.sponsor);
    const github = external(publicLinks?.github);
    return (
        <>
            <section className="mi-hero">
                <HeroTerrain />
                <div className="mi-hero-in">
                    <p className="mi-hero-beta">
                        <strong className="mi-hero-beta-label">Beta</strong>
                        {' · '}
                        <span>Bugs possible</span>
                        {stats && (
                            <span className="mi-hero-stats">
                                <strong>{' | '}</strong>
                                <strong>+{shortDown(stats.models)}</strong>
                                {' models · '}
                                {(stats.torrents ?? 0).toLocaleString('en')} torrents
                            </span>
                        )}
                    </p>
                    <h1>
                        Decentralized <em>search engine for open-weight AI</em>
                    </h1>
                    <p>
                        Find model weights across repositories and download them directly from publishers or from
                        community BitTorrent mirrors when available.
                    </p>
                    <SearchBox hero />
                    <div className="mi-suggestions">
                        <span>Explore</span>
                        {tags.map(([q, l]) => (
                            <a key={q} href={'/search?' + q}>
                                {l}
                            </a>
                        ))}
                    </div>
                    <a className="mi-button mi-button-quiet mi-hero-submit" href="/submit">
                        <Icon name="up" size={16} /> Submit a torrent
                    </a>
                </div>
            </section>
            <section className="mi-shell mi-feature">
                <div className="mi-section-heading">
                    <div>
                        <h2>Popular in the index</h2>
                        <p>Explore models people are downloading from their original publishers.</p>
                    </div>
                    <a href="/trending" className="mi-button mi-button-quiet">
                        View trending <Icon name="arrow" size={16} />
                    </a>
                </div>
                <Cards models={models} />
            </section>
            <div className="mi-shell mi-landing-sections">
                {github && (
                    <section className="mi-landing-section mi-landing-source" aria-labelledby="meridian-open-source">
                        <div>
                            <h2 id="meridian-open-source">Open source</h2>
                            <p>See how the index works, report an issue, or help build what comes next.</p>
                            <a className="mi-button mi-button-quiet" href={github} rel="noreferrer">
                                View on GitHub <Icon name="out" size={16} />
                            </a>
                        </div>
                        <div className="mi-source-art" aria-hidden="true">
                            <svg viewBox="0 0 400 200" fill="none">
                                <g stroke="currentColor" strokeWidth="1.5" opacity=".55">
                                    <path d="M25 101h350M99 101c46 0 43-52 90-52h150M174 101c48 0 44 51 92 51h73" />
                                </g>
                                <g fill="var(--mi-bg)" stroke="currentColor" strokeWidth="2">
                                    <circle cx="73" cy="101" r="7" />
                                    <circle cx="189" cy="49" r="7" />
                                    <circle cx="277" cy="49" r="7" />
                                    <circle cx="266" cy="152" r="7" />
                                    <circle cx="329" cy="152" r="7" />
                                    <circle cx="343" cy="101" r="7" />
                                </g>
                                <rect x="154" y="81" width="40" height="40" rx="12" fill="currentColor" />
                                <path
                                    d="m169 95-6 6 6 6m10-12 6 6-6 6"
                                    stroke="var(--mi-on-accent)"
                                    strokeWidth="1.5"
                                    strokeLinecap="round"
                                    strokeLinejoin="round"
                                />
                            </svg>
                        </div>
                    </section>
                )}
                <Support donate={donate} sponsor={sponsor} />
                <section className="mi-landing-section mi-landing-submit" aria-labelledby="meridian-submit">
                    <svg
                        className="mi-submit-orbit"
                        viewBox="0 0 360 300"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="1"
                        aria-hidden="true"
                    >
                        <circle cx="245" cy="135" r="74" />
                        <circle cx="245" cy="135" r="108" />
                        <circle cx="245" cy="135" r="142" />
                        <circle cx="245" cy="135" r="176" />
                        <circle cx="245" cy="135" r="210" />
                        <circle cx="181" cy="98" r="5" fill="currentColor" />
                        <circle cx="301" cy="212" r="4" fill="currentColor" />
                    </svg>
                    <div className="mi-submit-copy">
                        <h2 id="meridian-submit">Already seeding a model?</h2>
                        <p>Add its torrent so others can find it alongside the original release.</p>
                        <a className="mi-button mi-button-primary" href="/submit">
                            <Icon name="up" size={16} /> Submit a torrent
                        </a>
                    </div>
                </section>
                <section className="mi-landing-section mi-faq" aria-labelledby="meridian-faq">
                    <h2 id="meridian-faq">Frequently asked questions</h2>
                    {landingFaq.map(([question, answer]) => (
                        <details key={question} name="meridian-landing-faq">
                            <summary>
                                <span>{question}</span>
                                <span className="mi-faq-mark" aria-hidden="true" />
                            </summary>
                            <p>{answer}</p>
                        </details>
                    ))}
                </section>
            </div>
        </>
    );
}
const selects: [string, string, string[]][] = [
    ['provider', 'Source', ['hugging-face', 'model-scope', 'github']],
    [
        'task',
        'Task',
        [
            'text-generation',
            'text-to-image',
            'automatic-speech-recognition',
            'text-to-speech',
            'feature-extraction',
            'image-classification',
        ],
    ],
    ['format', 'File format', ['gguf', 'safetensors', 'onnx', 'bin']],
    ['torrent', 'Torrent availability', ['true', 'false']],
    ['sort', 'Sort by', ['relevance', 'popularity', 'size', 'published', 'updated']],
];
function Listing({ view = 'search', query = '', models, filters = {}, next, publisher, matchesLimited }: Props) {
    const isSearch = view === 'search';
    const title = view === 'publisher' ? publisher || 'Publisher' : (docTitle[view] ?? 'Models');
    const pagePath = view === 'publisher' ? '/publishers/' + encodeURIComponent(publisher ?? '') : '/' + view;
    const pageQuery = new URLSearchParams(filters);
    if (query) pageQuery.set('q', query);
    if (next) pageQuery.set('cursor', next);
    const nextHref = next ? pagePath + '?' + pageQuery.toString() : undefined;
    return (
        <div className="mi-shell mi-page">
            <Intro
                title={title}
                description={
                    view === 'trending'
                        ? 'Models ranked using download information reported by their sources.'
                        : view === 'recent'
                          ? 'Explore the latest releases with a published date.'
                          : view === 'publisher'
                            ? 'Models indexed for this publisher.'
                            : undefined
                }
            />
            {isSearch && (
                <>
                    <SearchBox initial={query} />
                    <form className="mi-filters" action="/search">
                        <input type="hidden" name="q" value={query} />
                        {selects.map(([n, label, options]) => (
                            <label key={n}>
                                {label}
                                <select name={n} defaultValue={filters[n] ?? ''}>
                                    <option value="">Any</option>
                                    {options.map((o) => (
                                        <option key={o} value={o}>
                                            {n === 'torrent'
                                                ? o === 'true'
                                                    ? 'Available'
                                                    : 'Unavailable'
                                                : o.replaceAll('-', ' ')}
                                        </option>
                                    ))}
                                </select>
                            </label>
                        ))}
                        <details
                            className="mi-more-filters"
                            open={
                                [
                                    'publisher',
                                    'architecture',
                                    'license',
                                    'quantization',
                                    'category',
                                    'min_parameters',
                                    'max_parameters',
                                    'min_size',
                                    'max_size',
                                ].some((k) => !!filters[k]) || undefined
                            }
                        >
                            <summary>More filters</summary>
                            <div className="mi-filter-extra">
                                {(
                                    [
                                        ['publisher', 'Publisher'],
                                        ['architecture', 'Architecture'],
                                        ['license', 'License'],
                                        ['quantization', 'Quantization'],
                                        ['category', 'Category'],
                                        ['min_parameters', 'Minimum parameters'],
                                        ['max_parameters', 'Maximum parameters'],
                                        ['min_size', 'Minimum size (bytes)'],
                                        ['max_size', 'Maximum size (bytes)'],
                                    ] as const
                                ).map(([n, label]) => (
                                    <label key={n}>
                                        {label}
                                        <input
                                            name={n}
                                            defaultValue={filters[n] ?? ''}
                                            inputMode={
                                                n.startsWith('min_') || n.startsWith('max_') ? 'numeric' : undefined
                                            }
                                        />
                                    </label>
                                ))}
                            </div>
                        </details>
                        <button className="mi-button mi-button-quiet" type="submit">
                            Apply filters
                        </button>
                    </form>
                </>
            )}
            <div className="mi-results-title">
                {query ? <h2>Results for “{query}”</h2> : <h2>Models</h2>}
                {isSearch &&
                    Object.entries(filters).some(
                        ([k, v]) => k !== 'q' && v && !(k === 'sort' && v === 'relevance'),
                    ) && (
                        <a className="mi-meta-link" href={'/search?q=' + encodeURIComponent(query)}>
                            Clear filters
                        </a>
                    )}
            </div>
            {matchesLimited && (
                <p className="mi-small" role="status">
                    Broad matches are limited. Refine your search or add a filter.
                </p>
            )}
            <Cards models={models} />
            {nextHref && (
                <a className="mi-button mi-button-quiet mi-next" href={nextHref}>
                    Next page <Icon name="arrow" size={16} />
                </a>
            )}
        </div>
    );
}
function Fact({ label, value }: { label: string; value?: ReactNode }) {
    return (
        <div>
            <dt>{label}</dt>
            <dd>{value ?? 'Unknown'}</dd>
        </div>
    );
}
function CopyMagnet({ uri }: { uri: string }) {
    const [copied, setCopied] = useState(false),
        [failed, setFailed] = useState(false);
    return (
        <>
            <button
                className="mi-button mi-button-quiet"
                type="button"
                onClick={async () => {
                    try {
                        await navigator.clipboard.writeText(uri);
                        setCopied(true);
                        setFailed(false);
                    } catch {
                        setFailed(true);
                    }
                }}
            >
                <Icon name={copied ? 'check' : 'link'} size={16} />
                {copied ? 'Copied' : 'Copy magnet'}
            </button>
            {failed && (
                <span role="status" className="mi-small">
                    Couldn’t copy. Open the magnet link instead.
                </span>
            )}
        </>
    );
}
function SafeCard({ card }: { card: string }) {
    // React escapes every text node. No raw HTML, automatic links, embeds, or external images.
    const chunks = card.slice(0, 65_536).split(/^(`{3,}[^\n]*)$/m);
    const out: ReactNode[] = [];
    let code = false;
    for (const [index, chunk] of chunks.entries()) {
        if (index % 2 === 1) {
            code = !code;
            continue;
        }
        const value = chunk.trim();
        if (!value) continue;
        if (code) {
            out.push(
                <pre key={index}>
                    <code>{value}</code>
                </pre>,
            );
            continue;
        }
        for (const [i, block] of value.split(/\n\s*\n/).entries()) {
            const key = index + '-' + i,
                lines = block.split('\n');
            if (lines.every((line) => /^\s*[-*] /.test(line))) {
                out.push(
                    <ul key={key}>
                        {lines.map((line, n) => (
                            <li key={n}>{line.replace(/^\s*[-*] /, '')}</li>
                        ))}
                    </ul>,
                );
                continue;
            }
            const heading = /^#{1,6}\s+(.+)$/.exec(lines[0]);
            if (heading) {
                out.push(<h3 key={key}>{heading[1]}</h3>);
                if (lines.length > 1) out.push(<p key={key + '-text'}>{lines.slice(1).join('\n')}</p>);
            } else out.push(<p key={key}>{block}</p>);
        }
    }
    return <div className="mi-model-card">{out}</div>;
}
function Detail({ model: m }: Props) {
    if (!m)
        return (
            <div className="mi-shell mi-page">
                <Intro title="Model not found" />
                <Empty
                    heading="This model isn’t available"
                    text="It may have moved or been removed by its publisher."
                />
            </div>
        );
    const upstream = external(m.upstream_url || m.url || m.sources?.find((s) => external(s.url))?.url),
        models = m.variants ?? [];
    return (
        <div className="mi-shell mi-page">
            <nav aria-label="Breadcrumb" className="mi-breadcrumb">
                <a href="/search">Models</a>
                <span>/</span>
                <a href={`/publishers/${encodeURIComponent(m.publisher)}`}>{m.publisher}</a>
            </nav>
            <div className="mi-detail-hero">
                <div>
                    <div className="mi-chips">
                        {[m.provider, m.task, m.license].filter(Boolean).map((v, i) => (
                            <span className="mi-chip" key={i}>
                                {v}
                            </span>
                        ))}
                    </div>
                    <Intro title={m.name} description={m.description} />
                </div>
                {upstream && (
                    <a className="mi-button mi-button-primary" href={upstream} target="_blank" rel="noreferrer">
                        Upstream repository <Icon name="out" size={16} />
                    </a>
                )}
            </div>
            <div className="mi-detail-layout">
                <div className="mi-detail-main">
                    <section className="mi-content-panel">
                        <h2>Model card</h2>
                        {m.model_card_text || m.model_card ? (
                            <SafeCard card={m.model_card_text || m.model_card || ''} />
                        ) : (
                            <p>{m.description || 'A model card wasn’t available from the source.'}</p>
                        )}
                    </section>
                    <section className="mi-content-panel">
                        <h2>Files</h2>
                        {m.files?.length ? (
                            <div className="mi-table-wrap">
                                <table className="mi-table">
                                    <thead>
                                        <tr>
                                            <th scope="col">File</th>
                                            <th scope="col">Size</th>
                                            <th scope="col">Checksum</th>
                                            <th scope="col">Source</th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {m.files.map((f) => (
                                            <tr key={f.path}>
                                                <td>
                                                    <Icon name="file" size={16} />
                                                    {f.path}
                                                </td>
                                                <td>{bytes(f.size_bytes ?? f.size)}</td>
                                                <td>
                                                    {f.checksum || f.sha256 ? (
                                                        <details>
                                                            <summary>View</summary>
                                                            <code className="mi-hash">{f.checksum || f.sha256}</code>
                                                        </details>
                                                    ) : (
                                                        'Unknown'
                                                    )}
                                                </td>
                                                <td>
                                                    {external(f.url) ? (
                                                        <a href={external(f.url)} target="_blank" rel="noreferrer">
                                                            Download <Icon name="out" size={13} />
                                                        </a>
                                                    ) : (
                                                        'Unknown'
                                                    )}
                                                </td>
                                            </tr>
                                        ))}
                                    </tbody>
                                </table>
                            </div>
                        ) : (
                            <p>No file metadata available. Check the upstream repository for downloads.</p>
                        )}
                    </section>
                    <section className="mi-content-panel">
                        <div className="mi-panel-head">
                            <h2>BitTorrent</h2>
                            <a
                                className="mi-button mi-button-quiet"
                                href={`/submit${upstream ? '?source_url=' + encodeURIComponent(upstream) + (m.revision ? '&revision=' + encodeURIComponent(m.revision) : '') : ''}`}
                            >
                                Submit torrent <Icon name="up" size={15} />
                            </a>
                        </div>
                        {m.torrents?.length ? (
                            <div className="mi-torrents">
                                {m.torrents.map((t) => {
                                    const href = magnet(t.magnet),
                                        file = local(t.metadata_url);
                                    return (
                                        <article key={t.id} className="mi-torrent">
                                            <div className="mi-panel-head">
                                                <h3>{t.name || 'Community torrent'}</h3>
                                                <span className="mi-chip">
                                                    {t.state === 'cryptographically_verified'
                                                        ? 'Cryptographically verified'
                                                        : ['metadata_validated', 'metadata-validated'].includes(
                                                                t.state ?? '',
                                                            )
                                                          ? 'Metadata validated'
                                                          : 'Community approved'}
                                                </span>
                                            </div>
                                            <p>
                                                {bytes(t.bytes)} · Seeders: {short(t.seeders)} · Leechers:{' '}
                                                {short(t.leechers)}
                                            </p>
                                            <div className="mi-actions">
                                                {href && (
                                                    <>
                                                        <a className="mi-button mi-button-primary" href={href}>
                                                            Open magnet <Icon name="out" size={15} />
                                                        </a>
                                                        <CopyMagnet uri={href} />
                                                    </>
                                                )}
                                                {file && (
                                                    <a className="mi-button mi-button-quiet" href={file} download>
                                                        <Icon name="download" size={15} /> .torrent
                                                    </a>
                                                )}
                                                <a
                                                    className="mi-meta-link"
                                                    href={`/report?torrent_id=${encodeURIComponent(t.id)}`}
                                                >
                                                    Report
                                                </a>
                                            </div>
                                        </article>
                                    );
                                })}
                            </div>
                        ) : (
                            <div className="mi-inline-empty">
                                <Icon name="layers" />
                                <p>No approved torrents for this model yet. The upstream link remains available.</p>
                            </div>
                        )}
                    </section>
                    {models.length > 0 && (
                        <section className="mi-content-panel">
                            <h2>Variants</h2>
                            <Cards models={models} />
                        </section>
                    )}
                </div>
                <aside className="mi-detail-aside">
                    <section className="mi-content-panel">
                        <h2>Model details</h2>
                        <dl className="mi-facts">
                            <Fact label="Architecture" value={m.architecture} />
                            <Fact label="Parameters" value={short(m.parameter_count ?? m.parameters)} />
                            <Fact label="Size" value={bytes(m.size_bytes)} />
                            <Fact label="License" value={m.license} />
                            <Fact label="Task" value={m.task} />
                            <Fact label="Formats" value={m.formats?.join(', ') || undefined} />
                            <Fact label="Quantizations" value={m.quantizations?.join(', ') || undefined} />
                            <Fact label="VRAM floor (weights only)" value={bytes(m.estimated_vram_bytes)} />
                            <Fact label="Published" value={date(m.published_at)} />
                            <Fact label="Updated" value={date(m.updated_at)} />
                            <Fact label="Revision" value={m.revision} />
                        </dl>
                    </section>
                    {m.sources?.length || m.revisions?.length ? (
                        <section className="mi-content-panel">
                            <h2>Sources and revisions</h2>
                            <ul>
                                {m.sources?.map((s) => (
                                    <li key={s.url}>
                                        {external(s.url) ? (
                                            <a href={external(s.url)} target="_blank" rel="noreferrer">
                                                {s.name} <Icon name="out" size={14} />
                                            </a>
                                        ) : (
                                            s.name
                                        )}
                                    </li>
                                ))}
                                {m.revisions?.map((r) => (
                                    <li key={r.id}>
                                        {external(r.url) ? (
                                            <a href={external(r.url)} target="_blank" rel="noreferrer">
                                                {r.revision || r.id}
                                            </a>
                                        ) : (
                                            r.revision || r.id
                                        )}
                                        {r.variant && <span className="mi-chip">{r.variant}</span>}
                                    </li>
                                ))}
                            </ul>
                        </section>
                    ) : null}
                </aside>
            </div>
        </div>
    );
}
declare global {
    interface Window {
        turnstile?: {
            render: (
                container: HTMLElement,
                opts: {
                    sitekey: string;
                    action: 'submit' | 'report';
                    'response-field': false;
                    callback: (token: string) => void;
                    'expired-callback': () => void;
                    'error-callback': () => void;
                },
            ) => string;
            remove: (id: string) => void;
        };
    }
}
function Challenge({ sitekey, action }: { sitekey?: string; action: 'submit' | 'report' }) {
    const id = useId(),
        [value, setValue] = useState('');
    useEffect(() => {
        if (!sitekey) return;
        let widget: string | undefined;
        let active = true;
        const element = document.getElementById(id);
        const render = () => {
            if (active && element && window.turnstile && !widget)
                widget = window.turnstile.render(element, {
                    sitekey,
                    action,
                    'response-field': false,
                    callback: setValue,
                    'expired-callback': () => setValue(''),
                    'error-callback': () => setValue(''),
                });
        };
        let code = document.querySelector<HTMLScriptElement>('script[data-mi-turnstile]');
        if (!code) {
            code = document.createElement('script');
            code.src = 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit';
            code.async = true;
            code.defer = true;
            code.dataset.miTurnstile = 'true';
            document.head.append(code);
        }
        code.addEventListener('load', render);
        render();
        return () => {
            active = false;
            code.removeEventListener('load', render);
            if (widget) window.turnstile?.remove(widget);
        };
    }, [id, sitekey, action]);
    return sitekey ? (
        <>
            <div id={id} />
            <input type="hidden" name="cf-turnstile-response" value={value} />
        </>
    ) : null;
}
function Csrf({ token }: { token?: string }) {
    return token ? <input type="hidden" name="_token" value={token} /> : null;
}
function Alert({ notice, error }: Props) {
    return error ? (
        <div className="mi-alert mi-alert-error" role="alert">
            {error}
        </div>
    ) : notice ? (
        <div className="mi-alert" role="status">
            {notice}
        </div>
    ) : null;
}
function Submission(p: Props) {
    const [params, setParams] = useState<URLSearchParams | null>(null);
    useEffect(() => {
        setParams(new URLSearchParams(window.location.search));
    }, []);
    const [issue, setIssue] = useState(''),
        [busy, setBusy] = useState(false);
    const report = p.view === 'report';
    useEffect(() => {
        const reset = () => setBusy(false);
        window.addEventListener('pageshow', reset);
        return () => window.removeEventListener('pageshow', reset);
    }, []);
    function submit(e: FormEvent<HTMLFormElement>) {
        const fields = new FormData(e.currentTarget);
        if (!report) {
            const file = fields.get('torrent');
            if (!(file instanceof File) || !file.size) {
                e.preventDefault();
                setIssue('Add the corresponding .torrent metadata file.');
                return;
            }
            if (file.size > 2 * 1024 * 1024) {
                e.preventDefault();
                setIssue('Torrent metadata must be 2 MiB or smaller.');
                return;
            }
        }
        if (p.turnstileKey && !fields.get('cf-turnstile-response')) {
            e.preventDefault();
            setIssue('Complete the verification before submitting.');
            return;
        }
        setIssue('');
        setBusy(true);
    }
    return (
        <div className="mi-shell mi-page">
            <div className="mi-form-layout">
                <div>
                    <Intro
                        title={report ? 'Report a torrent' : 'Submit a torrent'}
                        description={
                            report
                                ? 'Flag an incorrect, unsafe, or unauthorized listing for review.'
                                : 'Add a community distribution option to an existing upstream release.'
                        }
                    />
                    {!report && (
                        <section className="mi-how">
                            <h2>Before you submit</h2>
                            <ol>
                                <li>Check that the model’s license allows redistribution.</li>
                                <li>Create and seed the torrent in your BitTorrent client.</li>
                                <li>Provide the upstream repository and the exact revision.</li>
                            </ol>
                            <p>Only metadata is submitted. Meridian never hosts or seeds model weights.</p>
                        </section>
                    )}
                </div>
                <form
                    className="mi-form"
                    action={report ? '/report' : '/submit'}
                    method="post"
                    encType={report ? undefined : 'multipart/form-data'}
                    onSubmit={submit}
                >
                    <Csrf token={p.csrfToken} />
                    <Alert {...p} />
                    {issue && (
                        <div className="mi-alert mi-alert-error" role="alert">
                            {issue}
                        </div>
                    )}
                    {report ? (
                        <>
                            <label>
                                Torrent ID
                                <input
                                    required
                                    maxLength={100}
                                    name="torrent_id"
                                    key={params?.get('torrent_id') || p.reportingId}
                                    defaultValue={p.reportingId || params?.get('torrent_id') || ''}
                                />
                            </label>
                            <label>
                                Reason
                                <textarea
                                    required
                                    maxLength={2000}
                                    name="reason"
                                    rows={6}
                                    placeholder="Tell us what is wrong with this listing."
                                />
                            </label>
                        </>
                    ) : (
                        <>
                            <label>
                                Original model repository
                                <input
                                    required
                                    maxLength={400}
                                    type="url"
                                    name="source_url"
                                    placeholder="https://huggingface.co/publisher/model-name"
                                    key={params?.get('source_url') ?? ''}
                                    defaultValue={params?.get('source_url') ?? ''}
                                />
                            </label>
                            <label>
                                Exact revision
                                <input
                                    required
                                    maxLength={180}
                                    name="revision"
                                    placeholder="Full commit hash or exact release tag"
                                    key={params?.get('revision') ?? ''}
                                    defaultValue={params?.get('revision') ?? ''}
                                />
                            </label>
                            <p className="mi-small">
                                Use the full commit hash for Hugging Face or ModelScope, or the exact release tag for
                                GitHub.
                            </p>
                            <label>
                                Magnet link <span className="mi-optional">Optional</span>
                                <textarea name="magnet" maxLength={4096} rows={2} placeholder="magnet:?xt=urn:btih:…" />
                            </label>
                            <label>
                                .torrent file <span className="mi-optional">Metadata only</span>
                                <input required type="file" name="torrent" accept=".torrent,application/x-bittorrent" />
                            </label>
                            <p className="mi-small">
                                Upload the corresponding .torrent metadata file, up to 2 MiB. Meridian does not contact
                                peers to resolve magnet links.
                            </p>
                            <label className="mi-checkbox">
                                <input required type="checkbox" name="license_confirmed" value="true" />I confirm the
                                license permits redistribution of these files.
                            </label>
                            <label className="mi-checkbox">
                                <input required type="checkbox" name="seed_confirmed" value="true" />I confirm the
                                torrent is initially seeded.
                            </label>
                        </>
                    )}
                    <Challenge sitekey={p.turnstileKey} action={report ? 'report' : 'submit'} />
                    <button className="mi-button mi-button-primary" type="submit" disabled={busy}>
                        {busy ? 'Submitting…' : report ? 'Send report' : 'Submit for review'}{' '}
                        <Icon name="arrow" size={16} />
                    </button>
                </form>
            </div>
        </div>
    );
}
function Login(p: Props) {
    return (
        <div className="mi-shell mi-page mi-login">
            <Intro title="Administrator sign-in" description="Access the catalog and moderation dashboard." />
            <form className="mi-form" action="/admin/login" method="post">
                <Csrf token={p.csrfToken} />
                <Alert {...p} />
                <label>
                    Username
                    <input name="username" autoComplete="username" required maxLength={150} />
                </label>
                <label>
                    Password
                    <input type="password" name="password" autoComplete="current-password" required maxLength={256} />
                </label>
                <button className="mi-button mi-button-primary">
                    Sign in <Icon name="arrow" size={16} />
                </button>
            </form>
        </div>
    );
}
function AdminAction({
    action,
    id,
    label,
    token,
    reason = false,
}: {
    action: string;
    id: string;
    label: string;
    token?: string;
    reason?: boolean;
}) {
    return (
        <form action="/admin/actions" method="post" className="mi-admin-action">
            <Csrf token={token} />
            <input type="hidden" name="id" value={id} />
            <input type="hidden" name="action" value={action} />
            {reason && (
                <input aria-label={label + ' reason'} name="reason" maxLength={300} required placeholder="Reason" />
            )}
            <button type="submit" className="mi-button mi-button-quiet">
                {label}
            </button>
        </form>
    );
}
function AdminHealth({ health }: { health: NonNullable<AdminData['health']> }) {
    const cards = [
        {
            label: 'Database',
            value: health.database,
            tone: health.database === 'Healthy' ? 'good' : health.database ? 'warning' : 'muted',
            detail: 'Database connectivity',
        },
        {
            label: 'Scheduler',
            value: health.scheduler,
            tone: health.scheduler === 'Due' ? 'warning' : 'muted',
            detail: 'Status based on provider schedules, not worker connectivity',
        },
        {
            label: 'Memory',
            value: health.memory,
            tone: health.memory ? 'metric' : 'muted',
            detail: 'Resident memory of the web process',
        },
    ] as const;
    return (
        <dl className="mi-health-cards" aria-label="System health">
            {cards.map(({ label, value, tone, detail }) => (
                <div key={label} className="mi-health-card" data-tone={tone} title={detail}>
                    <dt>{label}</dt>
                    <dd>{value || 'Unavailable'}</dd>
                </div>
            ))}
        </dl>
    );
}
function AdminSectionLinks({ activeSection }: { activeSection: AdminSection }) {
    return adminSections.map(([key, label]) => (
        <Link
            key={key}
            href={key === 'overview' ? '/admin' : '/admin?section=' + key}
            aria-current={key === activeSection ? 'page' : undefined}
            onSuccess={() => {
                requestAnimationFrame(() => document.getElementById('admin-section-heading')?.focus());
            }}
        >
            {label}
        </Link>
    ));
}
function Admin({ admin = {}, csrfToken, ...p }: Props) {
    const activeSection = admin.section ?? 'overview';
    const selectedGroup = adminSections.find(([key]) => key === activeSection) ?? adminSections[0];
    const visibleGroups = selectedGroup[0] === 'overview' ? [] : [[...selectedGroup, admin[selectedGroup[0]]] as const];
    return (
        <div className="mi-shell mi-page">
            <div className="mi-detail-hero">
                <Intro
                    title="Index administration"
                    description="Manage providers, reviews, and the health of the catalog."
                />
                <form action="/admin/logout" method="post">
                    <Csrf token={csrfToken} />
                    <button className="mi-button mi-button-quiet" type="submit">
                        Sign out
                    </button>
                </form>
            </div>
            <Alert {...p} />
            <div className="mi-admin-layout">
                <nav className="mi-admin-nav mi-admin-nav-desktop" aria-label="Admin sections">
                    <AdminSectionLinks activeSection={activeSection} />
                </nav>
                <details className="mi-admin-switcher" key={activeSection}>
                    <summary>
                        <span>
                            Section <strong>{selectedGroup[1]}</strong>
                        </span>
                        <Icon name="down" size={16} />
                    </summary>
                    <nav className="mi-admin-nav" aria-label="Admin sections">
                        <AdminSectionLinks activeSection={activeSection} />
                    </nav>
                </details>
                <div className="mi-admin-content">
                    {activeSection === 'overview' && (
                        <section id="overview" className="mi-content-panel" aria-labelledby="admin-section-heading">
                            <h2 id="admin-section-heading" tabIndex={-1}>
                                Overview
                            </h2>
                            <dl className="mi-admin-facts">
                                {Object.entries(admin.counts ?? {}).map(([l, v]) => (
                                    <Fact key={l} label={l.replaceAll('_', ' ')} value={short(v)} />
                                ))}
                            </dl>
                            {admin.health ? (
                                <AdminHealth health={admin.health} />
                            ) : (
                                <p>Health metrics aren’t available.</p>
                            )}
                        </section>
                    )}
                    {visibleGroups.map(([key, label, items]) => (
                        <section
                            id={key}
                            className="mi-content-panel"
                            key={key}
                            aria-labelledby="admin-section-heading"
                        >
                            <h2 id="admin-section-heading" tabIndex={-1}>
                                {label}
                            </h2>
                            {key === 'providers' && (
                                <form method="post" action="/admin/actions" className="mi-admin-action mi-add-source">
                                    <Csrf token={csrfToken} />
                                    <input type="hidden" name="action" value="add_repository" />
                                    <label>
                                        Provider
                                        <select name="id" defaultValue="github">
                                            <option value="github">GitHub</option>
                                            <option value="model-scope">ModelScope publisher</option>
                                        </select>
                                    </label>
                                    <label>
                                        Repository or publisher
                                        <input
                                            name="repository"
                                            required
                                            maxLength={180}
                                            placeholder="owner/repository or publisher"
                                        />
                                    </label>
                                    <button className="mi-button mi-button-quiet" type="submit">
                                        Add source
                                    </button>
                                </form>
                            )}
                            {items?.length ? (
                                <div className="mi-admin-rows">
                                    {items.map((row) => (
                                        <article key={row.id}>
                                            <div className="mi-panel-head">
                                                <h3>{row.name || row.title || row.id}</h3>
                                                {(row.status || row.state) && (
                                                    <span className="mi-chip">{row.status || row.state}</span>
                                                )}
                                            </div>
                                            {(row.detail || row.description || row.reason) && (
                                                <p>{row.detail || row.description || row.reason}</p>
                                            )}
                                            {row.revision && (
                                                <p>
                                                    Revision: <code>{row.revision}</code>
                                                </p>
                                            )}
                                            {row.license && <p>License: {row.license}</p>}
                                            {row.evidence && <p>Evidence: {row.evidence}</p>}
                                            {row.created_at && <p>{date(row.created_at)}</p>}
                                            {external(row.source_url ?? row.url) && (
                                                <a
                                                    className="mi-meta-link"
                                                    href={external(row.source_url ?? row.url)}
                                                    target="_blank"
                                                    rel="noreferrer"
                                                >
                                                    Open upstream <Icon name="out" size={14} />
                                                </a>
                                            )}
                                            <div className="mi-actions">
                                                {key === 'pending' && (
                                                    <>
                                                        <AdminAction
                                                            action="approve"
                                                            id={row.id}
                                                            label="Approve"
                                                            token={csrfToken}
                                                        />
                                                        <AdminAction
                                                            action="reject"
                                                            id={row.id}
                                                            label="Reject"
                                                            reason
                                                            token={csrfToken}
                                                        />
                                                    </>
                                                )}
                                                {key === 'published' && (
                                                    <AdminAction
                                                        action="remove"
                                                        id={row.id}
                                                        label="Remove"
                                                        reason
                                                        token={csrfToken}
                                                    />
                                                )}{' '}
                                                {key === 'reports' && (
                                                    <AdminAction
                                                        action="resolve_report"
                                                        id={row.id}
                                                        label="Resolve"
                                                        reason
                                                        token={csrfToken}
                                                    />
                                                )}{' '}
                                                {key === 'jobs' &&
                                                    ['attention', 'failed'].includes(row.status ?? '') && (
                                                        <AdminAction
                                                            action="retry"
                                                            id={row.id}
                                                            label="Retry"
                                                            token={csrfToken}
                                                        />
                                                    )}{' '}
                                                {key === 'providers' && (
                                                    <form
                                                        method="post"
                                                        action="/admin/actions"
                                                        className="mi-admin-action"
                                                    >
                                                        <Csrf token={csrfToken} />
                                                        <input type="hidden" name="action" value="configure_provider" />
                                                        <input type="hidden" name="id" value={row.id} />
                                                        <label>
                                                            Interval (seconds)
                                                            <input
                                                                min={60}
                                                                max={1209600}
                                                                name="frequency"
                                                                type="number"
                                                                required
                                                                defaultValue={row.frequency ?? 60}
                                                            />
                                                        </label>
                                                        <label className="mi-checkbox">
                                                            <input
                                                                type="checkbox"
                                                                name="enabled"
                                                                value="true"
                                                                defaultChecked={row.enabled ?? true}
                                                            />
                                                            Enabled
                                                        </label>
                                                        <button className="mi-button mi-button-quiet">Save</button>
                                                    </form>
                                                )}
                                                {key === 'models' && (
                                                    <details>
                                                        <summary>Edit metadata</summary>
                                                        <form
                                                            method="post"
                                                            action="/admin/actions"
                                                            className="mi-form mi-form-embedded"
                                                        >
                                                            <Csrf token={csrfToken} />
                                                            <input type="hidden" name="action" value="update_model" />
                                                            <input type="hidden" name="id" value={row.id} />
                                                            <label>
                                                                Title
                                                                <input
                                                                    defaultValue={row.name || row.title}
                                                                    name="title"
                                                                    maxLength={160}
                                                                />
                                                            </label>
                                                            <label>
                                                                Description
                                                                <textarea
                                                                    defaultValue={row.description}
                                                                    name="description"
                                                                    maxLength={2000}
                                                                />
                                                            </label>
                                                            <label>
                                                                License
                                                                <input
                                                                    defaultValue={row.license}
                                                                    name="license"
                                                                    maxLength={80}
                                                                />
                                                            </label>
                                                            <button className="mi-button mi-button-quiet">
                                                                Save metadata
                                                            </button>
                                                        </form>
                                                    </details>
                                                )}
                                            </div>
                                        </article>
                                    ))}
                                </div>
                            ) : (
                                <p>No records in this section.</p>
                            )}
                        </section>
                    ))}
                </div>
            </div>
        </div>
    );
}
const information: Record<string, { description: string; sections: [string, ReactNode][] }> = {
    about: {
        description: '',
        sections: [
            [
                'What it is',
                'Meridian is a search engine for open-weight AI models. It brings model details, licenses, revisions, and download links from different repositories into one place. Where a community BitTorrent mirror is available, you can find it alongside the original source.',
            ],
            [
                'Why we built it',
                'A model can be publicly released and still be hard to find later. Repositories change, links disappear, and platforms make different decisions about what they carry. As policymakers debate new rules for how certain model weights are published and accessed, we think already-released weights should be easier to find and preserve wherever redistribution is permitted.',
            ],
            [
                'How it works',
                'Meridian indexes public metadata from sources such as Hugging Face, ModelScope, and GitHub. You can search and compare models, then download directly from the publisher. If the license allows redistribution, contributors can seed a copy and submit its torrent for review. Meridian lists the link; the publisher or the peers sharing it send you the files. We don’t host, proxy, or seed model weights.',
            ],
            [
                'How to help',
                <>
                    Share Meridian with someone who runs models locally,{' '}
                    <a href="/report">report an incorrect listing</a>, or <a href="/submit">submit a torrent</a> for a
                    model you’re allowed to share.
                </>,
            ],
        ],
    },
    privacy: {
        description: 'How the Meridian catalog handles information.',
        sections: [
            [
                'Public browsing',
                'You do not need a Meridian account to search or browse the catalog. The service may process technical request data for security, rate limiting, and troubleshooting.',
            ],
            [
                'Submissions and reports',
                'We process the model source, exact revision, metadata, declarations, and reports you provide to operate the moderation queue. Do not include private or unnecessary personal information. Approved torrent metadata may appear publicly.',
            ],
            [
                'Abuse prevention',
                'Where enabled, Cloudflare Turnstile helps distinguish legitimate submissions from automated abuse. External websites and torrent clients have their own privacy practices.',
            ],
            [
                'Requests',
                'Use the report form to flag a listing that exposes private information or includes an unauthorized link.',
            ],
        ],
    },
    terms: {
        description: 'Rules for using and contributing to the Meridian catalog.',
        sections: [
            [
                'Independent metadata index',
                'The catalog links to resources controlled by publishers and peers. Model availability, terms, and licenses may change. Review the upstream terms and verify what you download.',
            ],
            [
                'Submissions',
                'Only submit torrent metadata that you have permission to share for a model whose terms allow redistribution. Provide an exact revision and keep initial seeding available. Do not submit harmful, deceptive, or unauthorized material.',
            ],
            [
                'Moderation',
                'We may reject, remove, or restrict listings that cannot be validated or violate these terms. Use the report form to request review.',
            ],
            [
                'No guarantees',
                'The catalog is provided as available. It does not guarantee the authenticity, safety, availability, or suitability of third-party files. Rights that cannot be waived by law are unaffected.',
            ],
        ],
    },
};
function Info({ view = 'about' }: Props) {
    const data = information[view] ?? information.about;
    return (
        <div className="mi-shell mi-page mi-info">
            <Intro title={docTitle[view] ?? 'Information'} description={data.description} />
            {data.sections.map(([title, body]) => (
                <section className="mi-content-panel" key={title}>
                    <h2>{title}</h2>
                    {typeof body === 'string' ? <p>{body}</p> : <div className="mi-rich">{body}</div>}
                </section>
            ))}
        </div>
    );
}
export default function Index(p: Props) {
    const view = p.view ?? 'home';
    return (
        <Frame view={view} github={external(p.publicLinks?.github)}>
            {view === 'home' ? (
                <Home {...p} />
            ) : view === 'model' ? (
                <Detail {...p} />
            ) : ['search', 'trending', 'recent', 'publisher'].includes(view) ? (
                <Listing {...p} />
            ) : ['submit', 'report'].includes(view) ? (
                <Submission {...p} />
            ) : view === 'docs' ? (
                <MeridianDocs guide={p.docsGuide} />
            ) : view === 'login' ? (
                <Login {...p} />
            ) : view === 'admin' ? (
                <Admin {...p} />
            ) : (
                <Info {...p} />
            )}
        </Frame>
    );
}
