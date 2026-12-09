import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export type CmsPageRecord = {
    id: number;
    title: string;
    slug: string;
    kind: string;
    meta_description: string | null;
    meta_keywords: string | null;
    is_published: boolean;
    show_in_menu: boolean;
    menu_order: number;
};

export default function AdminCmsPages({ journal, pages }: { journal: Journal; pages: CmsPageRecord[] }) {
    const path = `/admin/journals/${journal.id}/cms/pages`;
    return (
        <JournalLayout journal={journal} title="CMS pages">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <div className="mb-8 mt-4 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">CMS pages</h1>
                <Link href={`${path}/create`} className={buttonVariants()}>
                    New page
                </Link>
            </div>
            {!pages.length && <p className="text-muted-foreground">No CMS pages have been created.</p>}
            <div className="grid gap-4">
                {pages.map((page) => (
                    <Card key={page.id}>
                        <CardHeader>
                            <CardTitle>
                                <Link href={`${path}/${page.id}`} className="hover:underline">
                                    {page.title}
                                </Link>
                            </CardTitle>
                            <div className="flex flex-wrap items-center gap-3 text-sm">
                                <Badge variant="secondary">{page.is_published ? 'Published' : 'Draft'}</Badge>
                                <span className="capitalize text-muted-foreground">
                                    {page.kind.replaceAll('_', ' ')}
                                </span>
                                <span className="text-muted-foreground">/page/{page.slug}</span>
                            </div>
                        </CardHeader>
                    </Card>
                ))}
            </div>
        </JournalLayout>
    );
}
