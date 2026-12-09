import { Link } from '@inertiajs/react';
import { Badge } from '@/components/ui/badge';
import { buttonVariants } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation } from '@/layouts/JournalLayout';

export type Institution = {
    id: number;
    name: string;
    slug: string;
    domain: string | null;
    abbreviation: string | null;
    address: string | null;
    contact_email: string | null;
    website: string | null;
    is_active: boolean;
};

export default function AdminInstitutions({
    institutions,
    page,
    lastPage,
}: {
    institutions: Institution[];
    page: number;
    lastPage: number;
}) {
    return (
        <JournalLayout journal={null} title="Institutions">
            <Link href="/admin" className="text-sm underline">
                Journal administration
            </Link>
            <div className="mb-8 mt-4 flex flex-wrap items-center justify-between gap-4">
                <h1 className="font-serif text-5xl">Institutions</h1>
                <Link href="/admin/institutions/create" className={buttonVariants()}>
                    Add institution
                </Link>
            </div>
            {!institutions.length && <p className="text-muted-foreground">No institutions on this page.</p>}
            <div className="grid gap-4">
                {institutions.map((item) => (
                    <Card key={item.id}>
                        <CardHeader>
                            <CardTitle>
                                <Link href={`/admin/institutions/${item.id}/edit`} className="hover:underline">
                                    {item.name}
                                </Link>
                            </CardTitle>
                            <div className="flex items-center gap-3 text-sm text-muted-foreground">
                                <Badge variant="outline">{item.is_active ? 'Active' : 'Inactive'}</Badge>
                                <span>{item.domain ?? item.slug}</span>
                            </div>
                        </CardHeader>
                    </Card>
                ))}
            </div>
            <PageNavigation page={page} lastPage={lastPage} url={(next) => `/admin/institutions?page=${next}`} />
        </JournalLayout>
    );
}
