import type { Metadata } from 'next';

import { getPost } from '@/lib/posts';

export default async function Page({ params }: Props) {
  const post = await getPost(params.slug);
  return <article>{post.body}</article>;
}

export async function generateStaticParams() {
  return [{ slug: 'hello' }];
}

export const metadata: Metadata = { title: 'Blog' };

export const revalidate = 60;

type Props = { params: { slug: string } };
