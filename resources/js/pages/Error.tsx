import '../../css/meridian.css';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <div className="mi-root">
            <main className="grid min-h-screen place-items-center px-6">
                <div className="grid max-w-md gap-4 rounded-3xl bg-[var(--mi-surface)] p-8 text-center">
                    <span className="text-sm font-semibold tracking-wide">{error.status}</span>
                    <h1 className="text-2xl font-semibold tracking-tight">{error.message}</h1>
                    <a className="mi-button mi-button-primary justify-self-center" href="/">
                        Back to Meridian
                    </a>
                </div>
            </main>
        </div>
    );
}
