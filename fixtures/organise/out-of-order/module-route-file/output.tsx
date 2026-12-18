import type { Metadata } from 'next';

import { getPost } from '@/lib/posts';

export const revalidate = 60;

export const metadata: Metadata = { title: 'Blog' };

export async function generateStaticParams() {
  return [{ slug: 'hello' }];
}

type Props = { params: { slug: string } };

export default async function Page({ params }: Props) {
  const post = await getPost(params.slug);
  return <article>{post.body}</article>;
}
