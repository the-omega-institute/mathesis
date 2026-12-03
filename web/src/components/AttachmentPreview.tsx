import { useEffect, useRef } from 'react';
import type { EvidenceInput } from '../lib/sourceBundle';

/** Local previews never send unpublished material to a third-party host. */
function Preview({ file, caption }: { file: File; caption: string }) {
  const imageRef = useRef<HTMLImageElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const audioRef = useRef<HTMLAudioElement>(null);
  const kind = /\.(png|jpe?g|gif|webp)$/i.test(file.name)
    ? 'image'
    : /\.(mp4|webm)$/i.test(file.name)
      ? 'video'
      : /\.(mp3|wav|ogg|m4a)$/i.test(file.name)
        ? 'audio'
        : null;
  useEffect(() => {
    if (!kind || typeof URL.createObjectURL !== 'function') return;
    const value = URL.createObjectURL(file);
    const media = imageRef.current ?? videoRef.current ?? audioRef.current;
    media?.setAttribute('src', value);
    return () => {
      media?.removeAttribute('src');
      URL.revokeObjectURL(value);
    };
  }, [file, kind]);
  if (!kind) return null;
  return (
    <figure className="attachment-preview">
      {kind === 'image' ? (
        <img ref={imageRef} alt={caption || file.name} />
      ) : kind === 'video' ? (
        <video ref={videoRef} controls preload="metadata" />
      ) : (
        <audio ref={audioRef} controls preload="metadata" />
      )}
      <figcaption>{caption || file.name}</figcaption>
    </figure>
  );
}

export function AttachmentPreview({ files }: { files: EvidenceInput[] }) {
  return (
    <div className="attachment-previews">
      {files.map((entry, i) => (
        <Preview key={`${i}-${entry.file.name}`} file={entry.file} caption={entry.description} />
      ))}
    </div>
  );
}
