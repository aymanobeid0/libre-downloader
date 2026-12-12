// A short burst of coloured pieces, drawn with CSS only.

const COLORS = ["#0f9d7a", "#2f80ed", "#e0a12b", "#e2557b", "#7b61ff", "#22a861", "#f2994a"];

export function Confetti({ pieces = 28 }: { pieces?: number }) {
  return (
    <div className="confetti" aria-hidden="true">
      {Array.from({ length: pieces }, (_, i) => {
        const angle = (i / pieces) * Math.PI * 2 + (i % 3) * 0.2;
        const dist = 60 + ((i * 37) % 70);
        return (
          <span
            key={i}
            style={
              {
                "--x": `${Math.cos(angle) * dist}px`,
                "--y": `${Math.sin(angle) * dist - 20}px`,
                "--r": `${(i * 47) % 360}deg`,
                "--d": `${(i % 5) * 40}ms`,
                background: COLORS[i % COLORS.length],
              } as React.CSSProperties
            }
          />
        );
      })}
    </div>
  );
}
