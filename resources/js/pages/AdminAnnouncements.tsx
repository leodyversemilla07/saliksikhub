import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export type AnnouncementRecord = {
    id: number;
    slug: string;
    title: string;
    kind: string;
    content: string;
    excerpt: string | null;
    is_pinned: boolean;
    is_published: boolean;
    published_at: string | null;
    expires_at: string | null;
};

export default function AdminAnnouncements({
    journal,
    announcements,
    page,
    lastPage,
}: {
    journal: Journal;
    announcements: AnnouncementRecord[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Manage announcements">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <div className="mb-8 mt-4 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">Manage announcements</h1>
                <Link href="/admin/announcements/create" className={buttonVariants()}>
                    New announcement
                </Link>
            </div>
            {!announcements.length && <p className="text-muted-foreground">No announcements on this page.</p>}
            <div className="grid gap-4">
                {announcements.map((announcement) => (
                    <Card key={announcement.id}>
                        <CardHeader>
                            <CardTitle>
                                <Link className="hover:underline" href={`/admin/announcements/${announcement.id}/edit`}>
                                    {announcement.title}
                                </Link>
                            </CardTitle>
                            <div className="flex gap-2">
                                <Badge variant="secondary">{announcement.is_published ? 'Published' : 'Draft'}</Badge>
                                {announcement.is_pinned && <Badge variant="outline">Pinned</Badge>}
                            </div>
                        </CardHeader>
                        {announcement.excerpt && (
                            <CardContent className="text-muted-foreground">{announcement.excerpt}</CardContent>
                        )}
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/admin/announcements?page=${next}`} />
        </JournalLayout>
    );
}
