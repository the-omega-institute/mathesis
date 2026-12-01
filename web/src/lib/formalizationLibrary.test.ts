import { describe, expect, it } from 'vitest';
import type { CollectedPaper, CollectedKnowledge, SharedFormalizationRequest } from '../api/types';
import type { SharedLibrary } from './sharedLibrary';
import {
  formalizationLibrary,
  layoutFormalizationLibrary,
  subjectFormalizationLibrary,
} from './formalizationLibrary';
import { paper737, request737, originalProof737 } from '../test/paper737Fixture';

const commit = 'b'.repeat(40);
const library: SharedLibrary = {
  sourceCommit: commit,
  digest: 'sha256:' + 'a'.repeat(64),
  nodes: [
    {
      id: 'Quantum/Base',
      title: 'Projection bound',
      abstract: '',
      domain: 'Quantum',
      source: `https://github.com/the-omega-institute/trureturing/blob/${commit}/Quantum/Base.lean`,
      formalized: true,
      x: 1000,
      y: 2000,
    },
    {
      id: 'Arith/Base',
      title: 'Integer identity',
      abstract: '',
      domain: 'Arith',
      source: '',
      formalized: true,
      x: 3000,
      y: 4000,
    },
  ],
  edges: [{ from: 'Arith/Base', to: 'Quantum/Base' }],
};
const paper = {
  id: 'paper-one',
  revision: '2',
  msc: ['15A15', '81P15'],
  title: 'A matrix bound',
  lean: { url: library.nodes[0]!.source, revision: commit },
  pdf: { url: 'https://example.org/paper.pdf', bytes: 1, sha256: 'a'.repeat(64) },
} as CollectedPaper;

describe('Mathesis formalization presentation', () => {
  it('includes independent paper targets without inventing their proof dependencies', () => {
    const ready = {
      ...paper737,
      request_alias: undefined,
      identity: 'example/paper/ready',
      work: 'hanna-a381355',
      state: 'ready' as const,
    };
    const verified = {
      ...paper737,
      request_alias: undefined,
      state: 'verified' as const,
      proofs: [originalProof737],
    };
    const preparing = {
      ...ready,
      identity: 'example/new-paper/preparing',
      work: 'unclassified-new-paper',
      state: 'preparing' as const,
    };
    const graph = formalizationLibrary(library, [], [], [], [], [ready, verified, preparing]);
    expect(graph.nodes).toHaveLength(library.nodes.length + 3);
    const nodes = graph.nodes.filter((node) => node.paperTarget);
    expect(nodes.map((node) => node.formalized)).toEqual([false, true, false]);
    expect(nodes.map((node) => node.subjects)).toEqual([['11'], ['11'], ['00']]);
    expect(graph.edges).toEqual(library.edges);
    expect(subjectFormalizationLibrary(graph, '11').nodes).toContain(nodes[0]);
    expect(subjectFormalizationLibrary(graph, '81').nodes).not.toContain(nodes[0]);
  });
  it('folds a checked paper alias into the same canonical node and preserves its original proof', () => {
    const verified = { ...paper737, state: 'verified' as const, proofs: [originalProof737] };
    const readyPort = {
      ...paper737,
      identity: 'example/paper-port/exclusions',
      state: 'ready' as const,
    };
    const graph = formalizationLibrary(library, [], [], [], [request737], [verified, readyPort]);
    expect(graph.nodes).toHaveLength(library.nodes.length + 1);
    const node = graph.nodes.find((node) => node.request?.number === 737)!;
    expect(node.id).toBe('request:737');
    expect(node.formalized).toBe(true);
    expect(node.paperTarget).toEqual(verified);
    expect(node.paperTarget?.proofs).toEqual([originalProof737]);
    expect(node.request).toBe(request737);
  });
  it('does not promote stale aliases, absent receipts or checked negations into positive graph results', () => {
    const badAlias = {
      ...paper737,
      state: 'verified' as const,
      proofs: [originalProof737],
      request_alias: { ...paper737.request_alias!, target_digest: 'f'.repeat(64) },
    };
    const independent = { ...paper737, request_alias: undefined };
    const graph = formalizationLibrary(
      library,
      [],
      [],
      [],
      [request737],
      [
        badAlias,
        { ...independent, state: 'verified', proofs: [] },
        {
          ...independent,
          state: 'disproved',
          proofs: [{ ...originalProof737, outcome: 'disproved' }],
        },
        {
          ...independent,
          state: 'source_conflict',
          proofs: [{ ...originalProof737, outcome: 'disproved' }],
        },
      ],
    );
    expect(graph.nodes).toHaveLength(library.nodes.length + 1);
    expect(graph.nodes.find((node) => node.request?.number === 737)?.formalized).toBe(false);
    expect(graph.nodes.some((node) => node.paperTarget)).toBe(false);
  });
  it('retains published knowledge even without an associated Mathesis paper', () => {
    const unrelated = { ...library.nodes[0]!, id: 'Quantum/Unrelated' };
    const graph = formalizationLibrary({ ...library, nodes: [...library.nodes, unrelated] }, [
      paper,
    ]);
    expect(graph.nodes.map((node) => node.id)).toEqual([
      'Quantum/Base',
      'Arith/Base',
      'Quantum/Unrelated',
    ]);
    expect(formalizationLibrary(library, []).nodes.map((node) => node.id)).toEqual([
      'Quantum/Base',
      'Arith/Base',
    ]);
  });
  it('classifies knowledge by its mathematics and retains exact paper associations separately', () => {
    const graph = formalizationLibrary(library, [paper]);
    expect(graph.nodes[0]!.subjects).toEqual(['81']);
    expect(graph.nodes[0]!.papers).toEqual([paper]);
    expect(graph.nodes[1]!.subjects).toEqual(['11']);
    expect(graph.nodes[1]!.papers).toEqual([]);
  });
  it('uses its own subject layout rather than upstream graph coordinates', () => {
    const graph = formalizationLibrary(library, [paper]);
    const before = layoutFormalizationLibrary(graph, '81');
    const after = layoutFormalizationLibrary(
      { ...graph, nodes: graph.nodes.map((node) => ({ ...node, x: -99, y: 12345 })) },
      '81',
    );
    expect(after).toEqual(before);
    expect(before.nodes.find((node) => node.id === 'Quantum/Base')!.x).toBeGreaterThan(
      before.nodes.find((node) => node.id === 'Arith/Base')!.x,
    );
    expect(layoutFormalizationLibrary(graph, '').nodes).toEqual([]);
  });
  it('retains required foundations across subjects without pulling in their unrelated results or later uses', () => {
    const arithmeticPaper = {
      ...paper,
      id: 'arithmetic-paper',
      msc: ['11A41'],
      lean: {
        ...paper.lean,
        url: `https://github.com/the-omega-institute/trureturing/blob/${commit}/Arith/Other.lean`,
      },
    } as CollectedPaper;
    const unrelated = {
      ...library.nodes[1]!,
      id: 'Arith/Other',
      source: arithmeticPaper.lean!.url,
    };
    const graph = formalizationLibrary(
      {
        ...library,
        nodes: [...library.nodes, unrelated],
        edges: [...library.edges, { from: 'Arith/Base', to: 'Arith/Other' }],
      },
      [paper, arithmeticPaper],
    );
    const quantum = subjectFormalizationLibrary(graph, '81');
    expect(quantum.nodes.map((node) => node.id)).toEqual(['Quantum/Base', 'Arith/Base']);
    expect(quantum.edges).toEqual([{ from: 'Arith/Base', to: 'Quantum/Base' }]);
    expect(subjectFormalizationLibrary(graph, '11').nodes.map((node) => node.id)).toEqual([
      'Arith/Base',
      'Arith/Other',
    ]);
    expect(subjectFormalizationLibrary(graph, '99').nodes).toEqual([]);
    const foundationPaper = {
      ...arithmeticPaper,
      id: 'foundation-paper',
      lean: {
        ...arithmeticPaper.lean!,
        url: `https://github.com/the-omega-institute/trureturing/blob/${commit}/Arith/Base.lean`,
      },
    } as CollectedPaper;
    const scoped = formalizationLibrary(
      { ...library, nodes: [...library.nodes, unrelated] },
      [paper],
      [],
      [paper, foundationPaper, arithmeticPaper],
    );
    expect(scoped.nodes.map((node) => node.id)).toEqual([
      'Quantum/Base',
      'Arith/Base',
      'Arith/Other',
    ]);
    expect(scoped.nodes.find((node) => node.id === 'Arith/Base')!.papers).toEqual([
      foundationPaper,
    ]);
  });
  it('shows current version proof targets without turning source associations into proof dependencies', () => {
    const knowledge = {
      work: paper.id,
      version: 2,
      statements: [{ id: 'C1', name: 'Theorem 1', kind: 'theorem', statement: 'A sharper bound.' }],
      formalizations: [
        {
          claim: 'C1',
          version: 2,
          state: 'open',
          target_digest: 'sha256:' + 'c'.repeat(64),
          proofs: [],
        },
      ],
    } as unknown as CollectedKnowledge;
    const graph = formalizationLibrary(library, [paper], [knowledge]);
    const result = graph.nodes.find((node) => node.claim === 'C1')!;
    expect(result.formalized).toBe(false);
    expect(result.subjects).toEqual(['15', '81']);
    expect(graph.edges.at(-1)).toEqual({ from: 'Quantum/Base', to: result.id, context: true });
    expect(
      formalizationLibrary(library, [{ ...paper, revision: '3' }], [knowledge]).nodes,
    ).toHaveLength(2);
  });
  it('does not classify a list of linked GitHub requests as verified or currently open results', () => {
    const withLinks = {
      ...paper,
      materials: {
        formalization_requests: [
          {
            label: 'Theorem 2',
            url: 'https://github.com/the-omega-institute/trureturing-requests/issues/274',
          },
        ],
      },
    } as CollectedPaper;
    expect(formalizationLibrary(library, [withLinks]).nodes).toHaveLength(2);
  });
  it('projects only live shared requests as hollow nodes with contextual source links', () => {
    const request = {
      number: 575,
      title: 'A sharper bound',
      state: 'claimed',
      url: 'https://github.com/the-omega-institute/trureturing-requests/issues/575',
      lean_source: library.nodes[0]!.source,
    } as SharedFormalizationRequest;
    const graph = formalizationLibrary(
      library,
      [],
      [],
      [],
      [
        request,
        { ...request, number: 576, state: 'closed' },
        { ...request, number: 577, state: 'merged' },
      ],
    );
    const node = graph.nodes.find((node) => node.id === 'request:575')!;
    expect(node.formalized).toBe(false);
    expect(node.subjects).toEqual(['81']);
    expect(graph.nodes).toHaveLength(3);
    expect(graph.edges.at(-1)).toEqual({ from: 'Quantum/Base', to: node.id, context: true });
    expect(subjectFormalizationLibrary(graph, '81').nodes).toContain(node);
    expect(subjectFormalizationLibrary(graph, '11').nodes).not.toContain(node);
  });
});
