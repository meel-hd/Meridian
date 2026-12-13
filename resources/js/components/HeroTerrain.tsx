import { useEffect, useRef } from 'react';

const width = 1440;
const height = 540;
const rows = 28;
const samples = 35;
type Point = { x: number; y: number };
type Cursor = Point & { strength: number };

function hill(x: number, depth: number, center: Point, spread: Point) {
    return Math.exp(-(((x - center.x) / spread.x) ** 2 + ((depth - center.y) / spread.y) ** 2));
}

// Cross-sections of an original low-relief terrain, projected toward the viewer.
const terrain = Array.from({ length: rows }, (_, row) => {
    const depth = row / (rows - 1);
    return Array.from({ length: samples }, (_, col) => {
        const x = (2 * col) / (samples - 1) - 1;
        const elevation =
            123 * hill(x, depth, { x: -0.61, y: 0.63 }, { x: 0.34, y: 0.54 }) +
            91 * hill(x, depth, { x: 0.63, y: 0.57 }, { x: 0.28, y: 0.52 }) +
            28 * hill(x, depth, { x: 0.18, y: 0.82 }, { x: 0.37, y: 0.29 }) -
            30 * hill(x, depth, { x: -0.07, y: 0.46 }, { x: 0.43, y: 0.3 }) +
            9 * Math.sin(10 * x - 5 * depth) +
            5 * Math.cos(12 * x + 7 * depth);
        return { x: width / 2 + x * (680 + 490 * depth), y: 64 + 460 * depth - elevation };
    });
});

function contour(points: Point[], cursor?: Cursor) {
    const displaced = points.map(({ x, y }) => ({
        x: Math.round(x),
        y: Math.round(y - (cursor ? cursor.strength * 24 * hill(x, y, cursor, { x: 217, y: 108 }) : 0)),
    }));
    let path = `M${displaced[0].x} ${displaced[0].y}`;
    for (let i = 1; i < displaced.length - 1; i += 1) {
        const { x, y } = displaced[i];
        const next = displaced[i + 1];
        path += `Q${x} ${y} ${Math.round((x + next.x) / 2)} ${Math.round((y + next.y) / 2)}`;
    }
    const last = displaced[displaced.length - 1];
    return `${path}T${last.x} ${last.y}`;
}

const restingPaths = terrain.map((points) => contour(points));

export default function HeroTerrain() {
    const svg = useRef<SVGSVGElement>(null);

    useEffect(() => {
        const drawing = svg.current;
        const region = drawing?.parentElement;
        if (!drawing || !region) return;
        const outlines = Array.from(drawing.querySelectorAll('path'));
        const motion = window.matchMedia('(prefers-reduced-motion: no-preference) and (any-hover: hover)');
        const pointer = { x: 0.5, y: 0.5, strength: 0 };
        const current = { ...pointer };
        const drawingStyle = drawing.style;
        let frame = 0;

        function restore() {
            window.cancelAnimationFrame(frame);
            frame = 0;
            pointer.strength = 0;
            current.strength = 0;
            outlines.forEach((path, index) => path.setAttribute('d', restingPaths[index]));
            drawingStyle.removeProperty('--mi-terrain-x');
            drawingStyle.removeProperty('--mi-terrain-y');
        }

        function render() {
            frame = 0;
            current.x += (pointer.x - current.x) * 0.22;
            current.y += (pointer.y - current.y) * 0.22;
            current.strength += (pointer.strength - current.strength) * 0.2;
            const active =
                Math.abs(current.x - pointer.x) > 0.001 ||
                Math.abs(current.y - pointer.y) > 0.001 ||
                Math.abs(current.strength - pointer.strength) > 0.005;
            if (!active && pointer.strength === 0) {
                restore();
                return;
            }

            const cursor = {
                x: current.x * width,
                y: ((current.y - 0.16) / 0.78) * height,
                strength: current.strength,
            };
            outlines.forEach((path, index) => path.setAttribute('d', contour(terrain[index], cursor)));
            drawingStyle.setProperty('--mi-terrain-x', `${(current.x - 0.5) * 32 * current.strength}px`);
            drawingStyle.setProperty('--mi-terrain-y', `${(current.y - 0.5) * 20 * current.strength}px`);
            if (active) frame = window.requestAnimationFrame(render);
        }

        function move(event: PointerEvent) {
            if (!motion.matches || event.pointerType !== 'mouse') return;
            const { left, top, width: regionWidth, height: regionHeight } = region!.getBoundingClientRect();
            if (!regionWidth || !regionHeight) return;
            pointer.x = (event.clientX - left) / regionWidth;
            pointer.y = (event.clientY - top) / regionHeight;
            if (current.strength === 0) {
                current.x = pointer.x;
                current.y = pointer.y;
            }
            pointer.strength = 1;
            if (!frame) frame = window.requestAnimationFrame(render);
        }

        function leave() {
            if (!pointer.strength) return;
            pointer.strength = 0;
            if (!frame) frame = window.requestAnimationFrame(render);
        }

        region.addEventListener('pointermove', move, { passive: true });
        region.addEventListener('pointerleave', leave);
        motion.addEventListener('change', restore);
        return () => {
            region.removeEventListener('pointermove', move);
            region.removeEventListener('pointerleave', leave);
            motion.removeEventListener('change', restore);
            window.cancelAnimationFrame(frame);
        };
    }, []);

    return (
        <svg
            ref={svg}
            className="mi-hero-terrain"
            aria-hidden="true"
            focusable="false"
            viewBox={`0 0 ${width} ${height}`}
            preserveAspectRatio="none"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.25"
        >
            {restingPaths.map((path) => (
                <path key={path} d={path} vectorEffect="non-scaling-stroke" />
            ))}
        </svg>
    );
}
