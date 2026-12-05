// The `video` block (v1 web/js/blocks.js R.video): a video the agent made or recorded, played in
// place with the browser's own controls, loaded through the host (ctx.media); full screen goes to the viewer with the
// answer's other pictures and videos, and Download and Show in folder sit top right like a picture's.
import { createSignal, Show, type JSX } from 'solid-js';
import { useBlockT } from './context.tsx';
import { Caption, MediaTools, useArrived, useMedia } from './Image.tsx';
import { MediaViewer, mediaAt, mediaSet, type ViewItem } from './Viewer.tsx';
import { zoomClose, zoomOpen } from '../motion/zoom.ts';
import { opt } from './read.ts';
import { CantShow } from './rich-ui.tsx';
import { Skeleton } from '../content/Skeleton.tsx';
import type { BlockProps } from './types.ts';
import '../css/media.css';

export function VideoBlock(props: BlockProps): JSX.Element {
  const t = useBlockT();
  const media = useMedia(props);
  const [broken, setBroken] = createSignal(false);
  const caption = (): string | undefined => opt(props.block['caption']);
  const bytes = useArrived();
  let video: HTMLVideoElement | undefined;
  const [view, setView] = createSignal<{ list: readonly ViewItem[]; at: number } | undefined>();
  // full screen is wisp's viewer, with the answer's other pictures and videos: the button, or the player's own
  // full screen, which hands over to it (v1 handOver)
  const open = (): void => {
    if (!video) return;
    video.pause();
    const from = video;
    zoomOpen(from, () => setView(mediaSet(from)));
  };
  const handOver = (): void => {
    if (document.fullscreenElement !== video) return;
    void document.exitFullscreen().catch(() => undefined);
    open();
  };
  return (
    <figure data-kit="rb-media" data-card="" data-part="block.video" data-video="" data-broken={broken() || media.url() === undefined ? '' : undefined}>
      <Show when={media.url() !== null} fallback={<Skeleton part="block.video.loading" shape="block" width="full" height="home-top" label={t('block.video.loading')} />}>
      <Show when={!broken() && media.url()} fallback={<CantShow part="block.video.missing">{t('block.video.missing')}</CantShow>}>
        {(src) => (
          <div data-kit="rb-media-box" data-loading={bytes.arrived() ? undefined : ''}>
            <Show when={!bytes.arrived()}>
              <Skeleton part="block.video.loading" shape="block" width="full" height="home-top" label={t('block.video.loading')} />
            </Show>
            <video
              ref={(el) => {
                video = el;
                bytes.check(el);
              }}
              data-kit="rb-video"
              src={src()}
              controls
              playsinline
              preload="metadata"
              aria-label={caption() ?? (media.name() || t('block.video.name'))}
              onLoadedMetadata={bytes.done}
              onError={() => setBroken(true)}
              onFullscreenChange={handOver}
            />
            <MediaTools src={src()} name={opt(props.block['source']) ?? media.name()} alt={caption() ?? media.name()} video part="video.tools" onFull={open} block={props.block} />
          </div>
        )}
      </Show>
      </Show>
      <Caption text={caption()} part="block.video.caption" />
      <Show when={view()}>{(v) => <MediaViewer list={v().list} at={v().at} onClose={(at) => zoomClose(() => (video ? mediaAt(video, at) : undefined), () => setView(undefined))} />}</Show>
    </figure>
  );
}
