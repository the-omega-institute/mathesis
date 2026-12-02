import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { currentMacros, normaliseMacros } from '../lib/macros';
import { KATEX_ERROR, MACROS } from '../test/katex';
import { LatexText, MacrosProvider, Markdown } from './Markdown';

describe('paper macros in KaTeX', () => {
  it('renders a preamble macro as an operator name instead of an error', () => {
    const { container } = render(
      <MacrosProvider macros={MACROS}>
        <LatexText source="Let $\rep(x) = \code{ab}$." />
      </MacrosProvider>,
    );
    expect(container.querySelector('.katex')).not.toBeNull();
    expect(container.querySelector(KATEX_ERROR)).toBeNull();
    expect(container.querySelector('.mop')).toHaveTextContent('rep');
    expect(container.querySelector('.texttt')).toHaveTextContent('ab');
  });

  it('shows an unknown command as an error without the macros', () => {
    const { container } = render(<LatexText source="Let $\rep(x)$." />);
    expect(container.querySelector(KATEX_ERROR)).not.toBeNull();
  });

  it('gives each render its own copy, so \\gdef does not leak', () => {
    const shared = { ...MACROS };
    const { container } = render(
      <MacrosProvider macros={shared}>
        <LatexText source="$\gdef\leak{x}\leak$" />
        <div className="second">
          <LatexText source="$\leak$" />
        </div>
      </MacrosProvider>,
    );
    expect(shared).toEqual(MACROS);
    expect(container.querySelector('.second')?.querySelector(KATEX_ERROR)).not.toBeNull();
  });

  it('treats missing or null macros as none', () => {
    expect(normaliseMacros(null)).toEqual({});
    expect(normaliseMacros(undefined)).toEqual({});
    expect(normaliseMacros({ '\\R': '\\mathbb{R}', bad: 'x', '\\n': 3 })).toEqual({
      '\\R': '\\mathbb{R}',
    });
    expect(currentMacros([{ macros: { '\\a': '1' } }, { macros: null }])).toEqual({});
    expect(currentMacros([{ macros: { '\\a': '1' } }, { macros: { '\\b': '2' } }])).toEqual({
      '\\b': '2',
    });
    expect(currentMacros([])).toEqual({});
  });
});

describe('mathematics in review reports', () => {
  it('renders conventional inline and display delimiters without changing mathematical content', () => {
    const text = String.raw`The bound is \(n \le 2t\).

\[
f(n)=\begin{cases}n-1 & n>0\\0 & n=0\end{cases}
\]`;
    const { container } = render(<Markdown text={text} texDelimiters lineBreaks />);
    expect(container.querySelectorAll('.katex')).toHaveLength(2);
    expect(container.querySelector('.katex-display')).not.toBeNull();
    expect(container.querySelector(KATEX_ERROR)).toBeNull();
    expect(container.querySelector('annotation')).toHaveTextContent(String.raw`n \le 2t`);
  });

  it('keeps TeX examples inside code literal and leaves existing dollar math intact', () => {
    const inline = String.raw`\(literal\)`;
    const display = String.raw`\[literal\]`;
    const text =
      '`' + inline + '`\n\n```tex\n' + display + '\n```\n\n~~~tex\n' + inline + '\n~~~\n\n$x+1$';
    const { container } = render(<Markdown text={text} texDelimiters />);
    expect(container.querySelectorAll('.katex')).toHaveLength(1);
    expect(container.querySelector('code')).toHaveTextContent(inline);
    expect(container.querySelector('pre code')).toHaveTextContent(display);
  });

  it('does not reinterpret escaped bibliography brackets in manuscript text', () => {
    const { container } = render(<LatexText source={String.raw`See \cite{Smith2026}.`} />);
    expect(container.querySelector('.katex')).toBeNull();
    expect(container).toHaveTextContent('[Smith2026]');
  });
});

describe('mathematical target readings', () => {
  it('preserves Unicode coefficient notation and nested parentheses from the original reading', () => {
    const text =
      'Define aₙ = [xⁿ⁻¹](F′/F) for every n ≥ 1. 对任意 n ≥ 1，令 aₙ = [xⁿ⁻¹](F′/F)。 Also [x^n](F^(m_n)).';
    const { container } = render(<Markdown text={text} literalRelativeLinks />);
    expect(container).toHaveTextContent(text);
    expect(container.querySelector('a')).toBeNull();
  });

  it('keeps qualified citations, TeX, and code in the mathematical reading', () => {
    const text =
      '[Source](https://example.org/paper), [Mail](mailto:author@example.org), [Archive](/papers), [Section](#proof), $x^n$, and `[x](F)`.';
    const { container } = render(<Markdown text={text} skipHtml literalRelativeLinks />);
    expect(screen.getByRole('link', { name: 'Source' })).toHaveAttribute(
      'href',
      'https://example.org/paper',
    );
    expect(screen.getByRole('link', { name: 'Mail' })).toHaveAttribute(
      'href',
      'mailto:author@example.org',
    );
    expect(screen.getByRole('link', { name: 'Archive' })).toHaveAttribute('href', '/papers');
    expect(screen.getByRole('link', { name: 'Section' })).toHaveAttribute('href', '#proof');
    expect(container.querySelector('.katex')).not.toBeNull();
    expect(container.querySelector('code')).toHaveTextContent('[x](F)');
  });

  it('retains the ordinary relative links used by other Markdown readers', () => {
    render(<Markdown text="[Relative reference](reference.md)" />);
    expect(screen.getByRole('link', { name: 'Relative reference' })).toHaveAttribute(
      'href',
      'reference.md',
    );
  });

  it('preserves link safety and HTML skipping when the option is enabled', () => {
    const { container } = render(
      <Markdown text="[Unsafe](javascript:sample) <b>plain</b>" skipHtml literalRelativeLinks />,
    );
    expect(container.querySelector('a')).toHaveAttribute('href', '');
    expect(container.querySelector('b')).toBeNull();
  });
});
