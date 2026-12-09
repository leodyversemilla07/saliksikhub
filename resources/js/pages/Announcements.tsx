import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

export default function Announcements({
    journal,
    announcements,
    page,
    lastPage,
}: {
    journal: Journal;
    announcements: { id: number; title: string; slug: string; excerpt: string | null; is_pinned: boolean }[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={journal} title="Announcements">
            <h1 className="mb-8 font-serif text-5xl">Announcements</h1>
            {!announcements.length && <p className="text-muted-foreground">No announcements on this page.</p>}
            <div className="grid max-w-3xl gap-4">
                {announcements.map((item) => (
                    <Card key={item.id}>
                        <CardHeader>
                            {item.is_pinned && (
                                <Badge variant="secondary" className="w-fit">
                                    Pinned
                                </Badge>
                            )}
                            <CardTitle>
                                <Link
                                    className="hover:underline"
                                    href={`/announcements/${encodeURIComponent(item.slug)}`}
                                >
                                    {item.title}
                                </Link>
                            </CardTitle>
                        </CardHeader>
                        {item.excerpt && <CardContent className="text-muted-foreground">{item.excerpt}</CardContent>}
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/announcements?page=${next}`} />
        </JournalLayout>
    );
}
