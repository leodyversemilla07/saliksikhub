import DOMPurify from 'dompurify';
import { useEffect, useState } from 'react';

export default function RichText({ content }: { content: string }) {
    const [sanitized, setSanitized] = useState<string | null>(null);

    useEffect(() => {
        setSanitized(
            DOMPurify.sanitize(content, {
                ALLOWED_TAGS: [
                    'a',
                    'b',
                    'blockquote',
                    'br',
                    'code',
                    'div',
                    'em',
                    'h2',
                    'h3',
                    'h4',
                    'hr',
                    'i',
                    'li',
                    'ol',
                    'p',
                    'pre',
                    'span',
                    'strong',
                    'table',
                    'tbody',
                    'td',
                    'th',
                    'thead',
                    'tr',
                    'u',
                    'ul',
                ],
                ALLOWED_ATTR: ['href', 'title', 'colspan', 'rowspan'],
            }),
        );
    }, [content]);

    return sanitized === null ? (
        <div className="whitespace-pre-wrap">{content}</div>
    ) : (
        <div className="journal-rich-text whitespace-pre-wrap" dangerouslySetInnerHTML={{ __html: sanitized }} />
    );
}
