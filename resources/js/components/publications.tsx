import { Link } from '@inertiajs/react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';

export interface Article {
    id: number;
    slug: string | null;
    title: string;
    authors: string;
    abstract: string;
    keywords: string;
    publication_date: string | null;
    doi: string | null;
    page_range: string | null;
    has_pdf: boolean;
}

export interface Issue {
    id: number;
    slug: string | null;
    issue_title: string;
    volume_number: number;
    issue_number: number;
    description: string;
    publication_date: string | null;
    doi: string | null;
}

export function Authors({ authors }: { authors: string }) {
    if (!authors.trim().startsWith('[')) return authors;
    try {
        const parsed: unknown = JSON.parse(authors);
        if (Array.isArray(parsed) && parsed.every((author) => typeof author === 'string')) {
            return parsed.join(', ');
        }
    } catch {
        // Historical records may contain unstructured text.
    }
    return authors;
}

export function ArticleList({ articles, emptyMessage }: { articles: Article[]; emptyMessage: string }) {
    if (!articles.length) return <p className="text-muted-foreground">{emptyMessage}</p>;
    return (
        <div className="grid max-w-3xl gap-4">
            {articles.map((item) => (
                <Card key={item.id}>
                    <CardHeader>
                        <CardTitle>
                            {item.slug ? (
                                <Link
                                    className="hover:underline"
                                    href={`/manuscripts/${encodeURIComponent(item.slug)}`}
                                >
                                    {item.title}
                                </Link>
                            ) : (
                                item.title
                            )}
                        </CardTitle>
                    </CardHeader>
                    <CardContent className="text-muted-foreground">
                        <Authors authors={item.authors} />
                    </CardContent>
                </Card>
            ))}
        </div>
    );
}

export function IssueLabel({ issue }: { issue: Issue }) {
    return (
        <span>
            Vol. {issue.volume_number}, No. {issue.issue_number}
            {issue.publication_date && ` · ${issue.publication_date}`}
        </span>
    );
}
