import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Metadata = {
    title: string | null;
    summary: string | null;
    keywords: string | null;
};

type Version = Metadata & {
    id: number;
    version_major: number;
    version_minor: number;
    version_stage: string;
    status: string;
    date_published: string | null;
};

export default function PublicationVersions({
    journal,
    manuscript,
    versions,
    currentVersion,
    page,
    lastPage,
}: {
    journal: Journal;
    manuscript: Metadata & { id: number; title: string };
    versions: Version[];
    currentVersion: number | null;
    page: number;
    lastPage: number;
}) {
    const manuscriptUrl = `/editor/manuscripts/${manuscript.id}`;
    const versionsUrl = `${manuscriptUrl}/versions`;
    return (
        <JournalLayout journal={journal} title="Publication versions">
            <div className="grid max-w-3xl gap-6">
                <Link href={manuscriptUrl} className="w-fit text-sm underline">
                    Back to manuscript
                </Link>
                <div>
                    <h1 className="font-serif text-4xl">Publication versions</h1>
                    <p className="mt-2 text-muted-foreground">{manuscript.title}</p>
                </div>
                <Card>
                    <CardHeader>
                        <CardTitle>Draft a correction</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <MetadataForm url={versionsUrl} data={manuscript} />
                    </CardContent>
                </Card>
                {versions.map((version) => (
                    <Card key={version.id}>
                        <CardHeader>
                            <div className="flex flex-wrap items-center gap-2">
                                <CardTitle>
                                    Version {version.version_major}.{version.version_minor}
                                </CardTitle>
                                <Badge variant="secondary" className="capitalize">
                                    {version.version_stage.replaceAll('_', ' ')}
                                </Badge>
                                <Badge variant="outline" className="capitalize">
                                    {version.status}
                                </Badge>
                                {currentVersion === version.id && <Badge>Current</Badge>}
                            </div>
                            {version.date_published && (
                                <p className="text-sm text-muted-foreground">{version.date_published}</p>
                            )}
                        </CardHeader>
                        <CardContent className="grid gap-4">
                            {version.status === 'draft' ? (
                                <>
                                    <MetadataForm url={`${versionsUrl}/${version.id}`} data={version} editing />
                                    <Form action={`${versionsUrl}/${version.id}/publish`} method="post">
                                        {({ processing }) => (
                                            <Button type="submit" disabled={processing}>
                                                Publish version
                                            </Button>
                                        )}
                                    </Form>
                                </>
                            ) : (
                                <>
                                    <p className="font-medium">{version.title}</p>
                                    <p className="whitespace-pre-wrap text-sm">{version.summary}</p>
                                </>
                            )}
                        </CardContent>
                    </Card>
                ))}
                <PageNavigation page={page} lastPage={lastPage} url={(number) => `${versionsUrl}?page=${number}`} />
            </div>
        </JournalLayout>
    );
}

function MetadataForm({ url, data, editing = false }: { url: string; data: Metadata; editing?: boolean }) {
    return (
        <Form action={url} method={editing ? 'put' : 'post'} className="grid gap-4">
            {({ errors, processing }) => (
                <>
                    <AccountField
                        name="title"
                        label="Article title"
                        required
                        maxLength={255}
                        defaultValue={data.title ?? ''}
                        error={errors.title}
                    />
                    <label className="grid gap-2 text-sm">
                        Abstract
                        <textarea
                            name="summary"
                            required
                            defaultValue={data.summary ?? ''}
                            rows={5}
                            maxLength={50000}
                            aria-invalid={!!errors.summary}
                            className="rounded-md border bg-background px-3 py-2"
                        />
                        {errors.summary && <span className="text-destructive">{errors.summary}</span>}
                    </label>
                    <AccountField
                        name="keywords"
                        label="Keywords"
                        required
                        maxLength={4000}
                        defaultValue={data.keywords ?? ''}
                        error={errors.keywords}
                    />
                    <Button type="submit" variant="outline" className="w-fit" disabled={processing}>
                        {editing ? 'Save draft' : 'Create draft'}
                    </Button>
                </>
            )}
        </Form>
    );
}
