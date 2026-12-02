import { t } from '../i18n/locale';

/** The review path, including the author's private and public options. */
export function ResearchCycle() {
  return (
    <figure className="home-cycle" aria-labelledby="research-cycle-title">
      <figcaption id="research-cycle-title">{t('From manuscript to research record')}</figcaption>
      <ol>
        <li>
          <span>{t('Submit')}</span>
          <p>{t('Papers, notes & conjectures')}</p>
        </li>
        <li>
          <span>{t('Review & compare')}</span>
          <p>{t('New mathematical information')}</p>
        </li>
        <li>
          <span>{t('Private report or public record')}</span>
          <p>{t('Decision & next steps')}</p>
        </li>
      </ol>
    </figure>
  );
}
