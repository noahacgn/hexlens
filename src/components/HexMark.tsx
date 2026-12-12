export function HexMark({ className = "h-5 w-5" }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      <path
        d="M12 2.25L20.44 7.125V16.875L12 21.75L3.56 16.875V7.125L12 2.25Z"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinejoin="round"
      />
      <circle
        cx="12"
        cy="12"
        r="3.2"
        stroke="currentColor"
        strokeWidth="1.5"
      />
      <path
        d="M12 2.25V8.8M12 15.2V21.75M3.56 7.125L9.2 10.4M14.8 13.6L20.44 16.875"
        stroke="currentColor"
        strokeWidth="1.15"
        strokeOpacity="0.45"
      />
    </svg>
  );
}
